//! mDNS browser for discovering StreamDeck PC servers.
//!
//! [`Browser::start`] subscribes to `_streamdeck._udp.local.`, resolves every
//! instance to SRV/TXT/A/AAAA, and forwards a deduplicated [`DiscoveryEvent`]
//! stream on a Tokio channel. Resolution and TXT parsing are done by
//! `mdns-sd`; this crate maps `ResolvedService` to [`DiscoveredServer`],
//! validates compatibility through [`DiscoveryTxt::ensure_compatible`], and
//! orders addresses with IPv4 first.
//!
//! Events are keyed by the fullname stored when the instance was resolved:
//! [`DiscoveryEvent::Removed`] carries the server ID learned from that
//! fullname, so consumers can remove the right server even if the goodbye
//! packet contains only the name. Servers whose TXT record cannot be parsed or
//! whose protocol version is incompatible produce
//! [`DiscoveryEvent::Incompatible`] instead of being silently dropped; they are
//! never reported as connectable.

use std::{
    collections::HashMap,
    fmt,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use mdns_sd::{
    IfKind, IfPredicate, Receiver, ScopedIp, ServiceDaemon, ServiceEvent, instance_name_unescaped,
};
use streamdeck_protocol::{DiscoveryTxt, MDNS_SERVICE_TYPE, ServerId};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::error::DiscoveryError;
use crate::util::{extract_server_id, order_addresses};

/// Capacity of the Tokio channel returned by [`Browser::start`].
///
/// Discovery events are infrequent (one per server appearance/change), so this
/// is generous; the forwarding task applies backpressure to the mDNS event
/// channel instead of dropping updates.
pub const DISCOVERY_EVENT_BUFFER: usize = 256;

/// Timeout passed to `mdns-sd`'s `verify` query.
///
/// [`Browser::verify`] uses it to confirm that a cached instance still exists.
/// If the server does not answer within this window, `mdns-sd` flushes the
/// cached records and emits a removal, which surfaces as
/// [`DiscoveryEvent::Removed`].
pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(3);

/// Delay before re-subscribing after the mDNS event channel closes.
const REBROWSE_DELAY: Duration = Duration::from_millis(250);

/// Bound on each graceful shutdown step.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// Configuration for [`Browser::start`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrowserConfig {
    /// Restrict mDNS to Wi-Fi/Ethernet IPv4 station interfaces.
    ///
    /// Android devices also have cellular, VPN, and Wi-Fi Direct interfaces;
    /// joining multicast on those produces noise and can fail. When `true`, the
    /// browser disables all interfaces and re-enables only interfaces whose
    /// name starts with `wlan` or `eth` (excluding `p2p`) that carry an IPv4
    /// address. Leave `false` on desktop platforms unless interface filtering
    /// is wanted.
    pub wifi_only: bool,
}

impl BrowserConfig {
    /// Default configuration: browse all interfaces.
    #[must_use]
    pub const fn new() -> Self {
        Self { wifi_only: false }
    }

    /// Enable or disable the Wi-Fi-only interface filter.
    #[must_use]
    pub const fn with_wifi_only(mut self, wifi_only: bool) -> Self {
        self.wifi_only = wifi_only;
        self
    }
}

/// A resolved, protocol-compatible StreamDeck server discovered over mDNS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredServer {
    /// Parsed TXT metadata: identity, display name, pairing mode, fingerprint,
    /// protocol version, and platform.
    pub txt: DiscoveryTxt,
    /// Escaped DNS-SD fullname, for example `"Studio PC [3f9a1c02]._streamdeck._udp.local."`.
    /// Stable key for [`Browser::verify`] and [`DiscoveryEvent::Removed`].
    pub fullname: String,
    /// SRV target hostname, for example `"sd-<uuid>.local."`.
    pub hostname: String,
    /// SRV port to pass to the transport's `connect`.
    pub port: u16,
    /// Candidate addresses, IPv4 preferred and sorted; IPv6 fallback sorted.
    /// Empty only if the daemon reported a resolved service without addresses.
    pub addresses: Vec<std::net::IpAddr>,
    /// Human-readable instance label (unescaped), without the service type.
    pub instance_label: String,
}

impl DiscoveredServer {
    /// First address to try when connecting, if any.
    #[must_use]
    pub fn primary_address(&self) -> Option<std::net::IpAddr> {
        self.addresses.first().copied()
    }
}

/// Event emitted by the discovery browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryEvent {
    /// A compatible server was resolved (or re-resolved with updated TXT or
    /// addresses). Consumers should upsert by `txt.server_id` and replace the
    /// stored address list.
    Resolved(DiscoveredServer),
    /// A previously seen instance was removed (goodbye, TTL expiry, or a
    /// successful [`Browser::verify`] flush). `server_id` is recovered from the
    /// stored fullname when known.
    Removed {
        /// Fullname of the removed instance.
        fullname: String,
        /// Server ID learned when the instance was resolved, if it was known.
        server_id: Option<ServerId>,
    },
    /// An instance was found but cannot be used by this build: its TXT record
    /// did not match the schema, or its protocol version is not supported.
    /// Never treat this as connectable.
    Incompatible {
        /// Fullname of the incompatible instance.
        fullname: String,
        /// Human-readable instance label.
        instance_label: String,
        /// Server ID if it could be extracted from the TXT record.
        server_id: Option<ServerId>,
        /// Protocol version advertised by a successfully parsed TXT record.
        ///
        /// `Some` means the discovery metadata is valid but this build does not
        /// support that version; `None` means the TXT record was malformed.
        protocol_version: Option<u16>,
        /// Human-readable reason (missing/invalid TXT key, unsupported protocol
        /// version, ...).
        reason: String,
    },
    /// The browser task could not re-subscribe after its mDNS event channel
    /// closed. The task retries automatically; this is informational.
    Error {
        /// Human-readable description.
        message: String,
    },
}

/// A handle to a running mDNS browse session.
///
/// The forwarding task stops when the browser is shut down/dropped, when the
/// event receiver is dropped, or when the mDNS daemon exits. Dropping the
/// browser without calling [`Browser::shutdown`] performs a best-effort
/// shutdown.
pub struct Browser {
    daemon: ServiceDaemon,
    closed: Arc<AtomicBool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl fmt::Debug for Browser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Browser")
            .field("closed", &self.closed.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Browser {
    /// Start browsing for `_streamdeck._udp.local.` servers.
    ///
    /// Must be called from within a Tokio runtime (the browser spawns a
    /// forwarding task). The returned receiver has a buffer of
    /// [`DISCOVERY_EVENT_BUFFER`] events; consumers should drain it promptly.
    ///
    /// # Errors
    ///
    /// * [`DiscoveryError::NoTokioRuntime`] if called outside a Tokio context.
    /// * [`DiscoveryError::Mdns`] if the mDNS daemon cannot start, the
    ///   interface filter cannot be applied, or the browse command is rejected.
    pub fn start(
        config: BrowserConfig,
    ) -> Result<(Self, mpsc::Receiver<DiscoveryEvent>), DiscoveryError> {
        if tokio::runtime::Handle::try_current().is_err() {
            return Err(DiscoveryError::NoTokioRuntime);
        }

        let daemon = ServiceDaemon::new()?;
        if config.wifi_only {
            apply_wifi_only_filter(&daemon)?;
        }
        let initial = daemon.browse(MDNS_SERVICE_TYPE)?;

        let (sender, receiver) = mpsc::channel(DISCOVERY_EVENT_BUFFER);
        let closed = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(run_browser(
            daemon.clone(),
            initial,
            sender,
            Arc::clone(&closed),
        ));

        Ok((
            Self {
                daemon,
                closed,
                task: Mutex::new(Some(task)),
            },
            receiver,
        ))
    }

    /// Ask `mdns-sd` to confirm a cached instance is still present.
    ///
    /// Call this after a failed connection attempt to a cached address: it
    /// re-queries SRV and address records for `fullname`. If the server answers,
    /// the cache (and a following [`DiscoveryEvent::Resolved`]) is refreshed
    /// with the current address; if it does not answer within
    /// [`VERIFY_TIMEOUT`], the cached records are flushed and a
    /// [`DiscoveryEvent::Removed`] is emitted asynchronously.
    ///
    /// The method returns as soon as the verify command is queued; the outcome
    /// arrives through the event receiver.
    ///
    /// # Errors
    ///
    /// * [`DiscoveryError::Shutdown`] if the browser has been shut down.
    /// * [`DiscoveryError::Mdns`] if the daemon rejects the command.
    // Async for API symmetry with the other lifecycle calls; the verify query
    // itself is queued to the daemon synchronously and its result arrives as an
    // event. Newer clippy names this lint `unused_async_trait_impl`.
    #[allow(clippy::unused_async, clippy::unused_async_trait_impl)]
    pub async fn verify(&self, fullname: &str) -> Result<(), DiscoveryError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(DiscoveryError::Shutdown);
        }
        self.daemon.verify(fullname.to_owned(), VERIFY_TIMEOUT)?;
        Ok(())
    }

    /// Stop browsing and shut down the mDNS daemon.
    ///
    /// Idempotent. The forwarding task is aborted after the daemon stops; the
    /// event receiver observes channel closure.
    ///
    /// # Errors
    ///
    /// Currently always returns `Ok(())`; daemon errors during shutdown are
    /// logged and treated as non-fatal.
    pub async fn shutdown(&self) -> Result<(), DiscoveryError> {
        if self.closed.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let handle = take_task(&self.task);
        let _ = self.daemon.stop_browse(MDNS_SERVICE_TYPE);
        match self.daemon.shutdown() {
            Ok(receiver) => {
                let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, receiver.recv_async()).await;
            }
            Err(err) => tracing::debug!(%err, "mDNS browser daemon shutdown skipped"),
        }
        if let Some(handle) = handle {
            handle.abort();
        }
        Ok(())
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.daemon.stop_browse(MDNS_SERVICE_TYPE);
        let _ = self.daemon.shutdown();
        if let Some(handle) = take_task(&self.task) {
            handle.abort();
        }
    }
}

fn take_task(task: &Mutex<Option<JoinHandle<()>>>) -> Option<JoinHandle<()>> {
    match task.lock() {
        Ok(mut guard) => guard.take(),
        Err(poisoned) => poisoned.into_inner().take(),
    }
}

/// Restrict the daemon to Wi-Fi/Ethernet IPv4 station interfaces.
///
/// `mdns-sd` enables all interfaces by default and applies interface selections
/// in order, so disabling `All` first and then enabling the predicate leaves
/// exactly the matching interfaces joined.
fn apply_wifi_only_filter(daemon: &ServiceDaemon) -> Result<(), DiscoveryError> {
    daemon.disable_interface(IfKind::All)?;
    daemon.enable_interface(IfKind::Predicate(IfPredicate::new(|interface| {
        (interface.name.starts_with("wlan") || interface.name.starts_with("eth"))
            && !interface.name.starts_with("p2p")
            && interface.ip().is_ipv4()
    })))?;
    Ok(())
}

async fn run_browser(
    daemon: ServiceDaemon,
    initial: Receiver<ServiceEvent>,
    sender: mpsc::Sender<DiscoveryEvent>,
    closed: Arc<AtomicBool>,
) {
    let mut subscription = Some(initial);
    let mut known: HashMap<String, Option<ServerId>> = HashMap::new();

    loop {
        if closed.load(Ordering::SeqCst) {
            break;
        }

        let events = match subscription.take() {
            Some(events) => events,
            None => match daemon.browse(MDNS_SERVICE_TYPE) {
                Ok(events) => events,
                Err(err) => {
                    tracing::warn!(%err, "failed to re-subscribe to mDNS browse; retrying");
                    let _ = sender
                        .send(DiscoveryEvent::Error {
                            message: format!("failed to re-subscribe to mDNS browse: {err}"),
                        })
                        .await;
                    if !wait_or_closed(&closed, REBROWSE_DELAY).await {
                        break;
                    }
                    continue;
                }
            },
        };

        while let Ok(event) = events.recv_async().await {
            let Some(translated) = translate_event(event, &mut known) else {
                continue;
            };
            if sender.send(translated).await.is_err() {
                // The consumer dropped its receiver; stop forwarding.
                return;
            }
        }

        if closed.load(Ordering::SeqCst) {
            break;
        }
        tracing::warn!("mDNS browse subscription ended; re-subscribing");
        if !wait_or_closed(&closed, REBROWSE_DELAY).await {
            break;
        }
    }
}

/// Whether to keep waiting after `duration`: `false` if shutdown was requested.
async fn wait_or_closed(closed: &AtomicBool, duration: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + duration;
    loop {
        if closed.load(Ordering::SeqCst) {
            return false;
        }
        if tokio::time::Instant::now() >= deadline {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Map one `mdns-sd` event to a discovery event, updating the fullname →
/// server ID table used to annotate removals.
fn translate_event(
    event: ServiceEvent,
    known: &mut HashMap<String, Option<ServerId>>,
) -> Option<DiscoveryEvent> {
    match event {
        ServiceEvent::ServiceResolved(resolved) => {
            let fullname = resolved.get_fullname().to_owned();
            let instance_label = instance_name_unescaped(&fullname);
            let hostname = resolved.get_hostname().to_owned();
            let port = resolved.get_port();
            let properties: Vec<(String, String)> = resolved
                .get_properties()
                .iter()
                .map(|property| (property.key().to_owned(), property.val_str().to_owned()))
                .collect();
            let id_hint = extract_server_id(&properties);
            known.insert(fullname.clone(), id_hint);

            let parsed = DiscoveryTxt::from_properties(
                properties
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            );
            let txt = match parsed {
                Ok(txt) => txt,
                Err(err) => {
                    tracing::debug!(%fullname, error = %err, "ignoring discovery TXT that does not match this schema");
                    return Some(DiscoveryEvent::Incompatible {
                        fullname,
                        instance_label,
                        server_id: id_hint,
                        protocol_version: None,
                        reason: err.to_string(),
                    });
                }
            };

            if let Err(err) = txt.ensure_compatible() {
                tracing::debug!(
                    %fullname,
                    server_id = %txt.server_id,
                    error = %err,
                    "ignoring server with an incompatible protocol version"
                );
                return Some(DiscoveryEvent::Incompatible {
                    fullname,
                    instance_label,
                    server_id: Some(txt.server_id),
                    protocol_version: Some(txt.protocol_version),
                    reason: err.to_string(),
                });
            }

            // IPv4 first; fall back to IPv6 only when no IPv4 address exists.
            let addresses = order_addresses(
                resolved.get_addresses_v4(),
                resolved
                    .get_addresses()
                    .iter()
                    .filter_map(|scoped| match scoped {
                        ScopedIp::V6(v6) => Some(*v6.addr()),
                        // `ScopedIp` is non-exhaustive; only IPv6 is needed here.
                        _ => None,
                    }),
            );
            known.insert(fullname.clone(), Some(txt.server_id));
            Some(DiscoveryEvent::Resolved(DiscoveredServer {
                txt,
                fullname,
                hostname,
                port,
                addresses,
                instance_label,
            }))
        }
        ServiceEvent::ServiceRemoved(_service_type, fullname) => {
            let server_id = known.remove(&fullname).flatten();
            Some(DiscoveryEvent::Removed {
                fullname,
                server_id,
            })
        }
        // `ServiceFound` and browse start/stop events carry no resolved data;
        // `ServiceResolved`/`ServiceRemoved` are the events consumers act on.
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn browser_config_builder_sets_wifi_only() {
        assert!(!BrowserConfig::default().wifi_only);
        assert!(!BrowserConfig::new().wifi_only);
        assert!(BrowserConfig::new().with_wifi_only(true).wifi_only);
        assert!(
            !BrowserConfig::new()
                .with_wifi_only(true)
                .with_wifi_only(false)
                .wifi_only
        );
    }

    #[test]
    fn discovered_server_primary_address_is_first() {
        let machine = DiscoveredServer {
            txt: sample_txt(),
            fullname: "PC [00000000]._streamdeck._udp.local.".to_owned(),
            hostname: "sd-00000000.local.".to_owned(),
            port: 41920,
            addresses: vec![
                std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20)),
                std::net::IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 5)),
            ],
            instance_label: "PC [00000000]".to_owned(),
        };
        assert_eq!(
            machine.primary_address(),
            Some(std::net::IpAddr::V4(std::net::Ipv4Addr::new(
                192, 168, 1, 20
            )))
        );
        let empty = DiscoveredServer {
            addresses: Vec::new(),
            ..machine
        };
        assert_eq!(empty.primary_address(), None);
    }

    fn sample_txt() -> DiscoveryTxt {
        use streamdeck_protocol::{
            CertificateFingerprint, DisplayName, PROTOCOL_VERSION, PairingMode, ServerPlatform,
            TransportProtocol,
        };
        DiscoveryTxt {
            server_id: ServerId::new(),
            name: DisplayName::new("PC").expect("display name"),
            protocol_version: PROTOCOL_VERSION,
            protocol: TransportProtocol::Quic,
            fingerprint: CertificateFingerprint::from_bytes([0x11; 32]),
            pairing: PairingMode::Pin,
            platform: ServerPlatform::Windows,
        }
    }
}

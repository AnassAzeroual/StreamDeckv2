//! mDNS advertiser for a StreamDeck PC server.
//!
//! [`Advertiser::start`] publishes one `_streamdeck._udp.local.` service with
//! the server identity and TXT metadata from [`DiscoveryTxt`]. Addresses are
//! managed by `mdns-sd` (`enable_addr_auto`), so a LAN IP change is picked up
//! by the daemon's 5 s interface check and re-announced without restarting the
//! server. [`Advertiser::update`] republishes changed TXT metadata (for example
//! the pairing mode) while keeping the same instance name and hostname.
//!
//! A monitor thread follows `mdns-sd` name-conflict and IP-change events:
//! conflict renames update the tracked [`Advertiser::fullname`] (used for
//! unregistering) and are exposed through [`AdvertiserStatus`].

use std::{
    collections::BTreeSet,
    fmt,
    net::IpAddr,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use mdns_sd::{DaemonEvent, Receiver, ServiceDaemon, ServiceInfo, instance_name_unescaped};
use streamdeck_protocol::{
    DiscoveryTxt, MAX_INSTANCE_LABEL_BYTES, MDNS_SERVICE_TYPE, ServerId, mdns_host_name,
    mdns_instance_name,
};

use crate::error::DiscoveryError;
use crate::util::is_service_fullname;

/// Default TTL for SRV and address records, in seconds.
///
/// Shorter than the RFC 6762 default of 120 s so a client that missed a
/// goodbye or IP-change announcement stops using a stale address sooner.
pub const DEFAULT_HOST_TTL_SECS: u32 = 60;

/// Default TTL for PTR and TXT records, in seconds.
///
/// Much shorter than the RFC 6762 default of 4500 s: TXT carries the pairing
/// mode and certificate fingerprint, which should converge within minutes.
pub const DEFAULT_OTHER_TTL_SECS: u32 = 300;

/// How long a graceful shutdown waits for each `mdns-sd` acknowledgement.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// TTL settings for the advertised service.
///
/// Values must be within the range accepted by `mdns-sd` (10 s through
/// 2^31-1 s) and are validated by [`Advertiser::start`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveryOptions {
    /// TTL for SRV and address records, in seconds. Default: 60.
    pub host_ttl_secs: u32,
    /// TTL for PTR and TXT records, in seconds. Default: 300.
    pub other_ttl_secs: u32,
}

impl Default for DiscoveryOptions {
    fn default() -> Self {
        Self {
            host_ttl_secs: DEFAULT_HOST_TTL_SECS,
            other_ttl_secs: DEFAULT_OTHER_TTL_SECS,
        }
    }
}

impl DiscoveryOptions {
    /// Construct explicit TTL settings.
    #[must_use]
    pub const fn new(host_ttl_secs: u32, other_ttl_secs: u32) -> Self {
        Self {
            host_ttl_secs,
            other_ttl_secs,
        }
    }

    pub(crate) fn validate(self) -> Result<(), DiscoveryError> {
        let min = ServiceInfo::MIN_TTL;
        let max = ServiceInfo::MAX_TTL;
        if !(min..=max).contains(&self.host_ttl_secs) {
            return Err(DiscoveryError::InvalidTtl {
                field: "host_ttl_secs",
                value: self.host_ttl_secs,
                min,
                max,
            });
        }
        if !(min..=max).contains(&self.other_ttl_secs) {
            return Err(DiscoveryError::InvalidTtl {
                field: "other_ttl_secs",
                value: self.other_ttl_secs,
                min,
                max,
            });
        }
        Ok(())
    }
}

/// Snapshot of a running advertisement's observed state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdvertiserStatus {
    /// Fullname currently advertised (may include a conflict-resolution suffix).
    pub fullname: String,
    /// Human-readable instance label, without the service type.
    pub instance_label: String,
    /// Hostname currently advertised for the SRV target.
    pub hostname: String,
    /// Whether a name conflict caused a rename since the last (re)register.
    pub name_conflict: bool,
    /// Local addresses reported by the daemon's `IpAdd`/`IpDel` events.
    pub local_addresses: Vec<IpAddr>,
    /// Most recent daemon-level error, if any.
    pub last_error: Option<String>,
}

/// Internal state shared with the monitor thread.
struct AdvertiserState {
    txt: DiscoveryTxt,
    fullname: String,
    instance_label: String,
    hostname: String,
    name_conflict: bool,
    local_addresses: BTreeSet<IpAddr>,
    last_error: Option<String>,
}

/// A published `_streamdeck._udp.local.` service.
///
/// Dropping the advertiser performs a best-effort unregister and daemon
/// shutdown; call [`Advertiser::shutdown`] from async code for a graceful
/// goodbye and synchronous confirmation.
pub struct Advertiser {
    daemon: ServiceDaemon,
    server_id: ServerId,
    port: u16,
    options: DiscoveryOptions,
    state: Arc<Mutex<AdvertiserState>>,
    closed: AtomicBool,
    /// Protocol version represented by this advertisement when it is a legacy
    /// alias (the primary advertisement has `None`).
    compat_version: Option<u16>,
    /// Additional legacy advertisements for the same server, port and
    /// certificate.
    compat_advertisers: Vec<Advertiser>,
}

impl fmt::Debug for Advertiser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Advertiser")
            .field("server_id", &self.server_id)
            .field("port", &self.port)
            .field("fullname", &self.fullname())
            .field("closed", &self.closed.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl Advertiser {
    /// Start advertising `txt` on `port` using `options`.
    ///
    /// The mDNS instance name is [`mdns_instance_name`] (`"<name> [<id8>]"`),
    /// the hostname is [`mdns_host_name`] (`"sd-<server-id>.local."`), and the
    /// TXT record is [`DiscoveryTxt::to_properties`]. Addresses are auto-filled
    /// from the host's interfaces, so the advertised A/AAAA records follow LAN
    /// IP changes.
    ///
    /// # Errors
    ///
    /// * [`DiscoveryError::InvalidPort`] if `port == 0`.
    /// * [`DiscoveryError::InvalidTtl`] if a TTL is out of range.
    /// * [`DiscoveryError::Mdns`] if the daemon cannot bind UDP 5353 or the
    ///   service cannot be registered.
    pub fn start(
        txt: DiscoveryTxt,
        port: u16,
        options: DiscoveryOptions,
    ) -> Result<Self, DiscoveryError> {
        Self::start_for_version(txt, port, options, None)
    }

    /// Advertise one server as multiple protocol versions.
    ///
    /// Clients older than the compatibility window filter on an exact mDNS
    /// `pv` value before opening QUIC. This publishes the normal service plus
    /// one legacy alias per additional version, all pointing at the same port
    /// and certificate. `txt.protocol_version` is the current version.
    ///
    /// # Errors
    ///
    /// Same as [`Self::start`]. If any alias cannot be registered, the
    /// advertisements created so far are dropped (best-effort goodbye).
    pub fn start_with_supported_protocols(
        txt: DiscoveryTxt,
        port: u16,
        options: DiscoveryOptions,
        protocol_versions: &[u16],
    ) -> Result<Self, DiscoveryError> {
        let mut primary = Self::start(txt.clone(), port, options)?;
        for &version in protocol_versions {
            if version == txt.protocol_version {
                continue;
            }
            let mut legacy = txt.clone();
            legacy.protocol_version = version;
            let alias = Self::start_for_version(legacy, port, options, Some(version))?;
            tracing::info!(
                version,
                fullname = %alias.fullname(),
                "mDNS compatibility advertisement active"
            );
            primary.compat_advertisers.push(alias);
        }
        Ok(primary)
    }

    fn start_for_version(
        txt: DiscoveryTxt,
        port: u16,
        options: DiscoveryOptions,
        compat_version: Option<u16>,
    ) -> Result<Self, DiscoveryError> {
        options.validate()?;
        if port == 0 {
            return Err(DiscoveryError::InvalidPort(port));
        }

        let server_id = txt.server_id;
        let instance_label = Self::instance_label_for(&txt, compat_version);
        let info = build_service_info(&txt, &instance_label, port, options, compat_version)?;

        let daemon = ServiceDaemon::new()?;
        let fullname = info.get_fullname().to_owned();
        let state = Arc::new(Mutex::new(AdvertiserState {
            txt,
            fullname: fullname.clone(),
            instance_label: instance_name_unescaped(&fullname),
            hostname: info.get_hostname().to_owned(),
            name_conflict: false,
            local_addresses: BTreeSet::new(),
            last_error: None,
        }));

        match daemon.monitor() {
            Ok(receiver) => spawn_monitor(receiver, Arc::clone(&state)),
            Err(err) => tracing::warn!(
                %err,
                "could not start the mDNS monitor; conflict renames and IP changes will not be tracked"
            ),
        }

        daemon.register(info)?;

        Ok(Self {
            daemon,
            server_id,
            port,
            options,
            state,
            closed: AtomicBool::new(false),
            compat_version,
            compat_advertisers: Vec::new(),
        })
    }

    fn instance_label_for(txt: &DiscoveryTxt, compat_version: Option<u16>) -> String {
        match compat_version {
            Some(version) => legacy_instance_label(txt, version),
            None => mdns_instance_name(&txt.name, txt.server_id),
        }
    }

    /// Republish the advertisement with updated TXT metadata and/or display name.
    ///
    /// Used for pairing-window changes (for example `pairing` switching between
    /// [`streamdeck_protocol::PairingMode::Pin`] and
    /// [`streamdeck_protocol::PairingMode::Disabled`]) and live PC renames. If
    /// the display name changed, a new DNS-SD instance is registered and the old
    /// fullname is unregistered so browsers converge on the new name; if only
    /// TXT metadata changed, the instance name/hostname are preserved. Calling
    /// `update` with a different [`ServerId`] is rejected.
    ///
    /// # Errors
    ///
    /// * [`DiscoveryError::Shutdown`] if the advertiser was shut down.
    /// * [`DiscoveryError::ServerIdMismatch`] if `txt.server_id` differs.
    /// * [`DiscoveryError::Mdns`] if the daemon rejects the registration.
    pub fn update(&self, txt: DiscoveryTxt) -> Result<(), DiscoveryError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(DiscoveryError::Shutdown);
        }
        if txt.server_id != self.server_id {
            return Err(DiscoveryError::ServerIdMismatch);
        }
        let alias_template = txt.clone();

        let old_fullname = lock_state(&self.state).fullname.clone();

        // Preserve a conflict-resolved instance label when the display name did
        // not change, so an update does not re-probe the original (losing) name.
        let instance_label = {
            let state = lock_state(&self.state);
            if state.name_conflict && state.txt.name == txt.name {
                state.instance_label.clone()
            } else {
                Self::instance_label_for(&txt, self.compat_version)
            }
        };
        let info = build_service_info(
            &txt,
            &instance_label,
            self.port,
            self.options,
            self.compat_version,
        )?;
        let new_fullname = info.get_fullname().to_owned();
        self.daemon.register(info.clone())?;

        // A display-name change yields a different DNS-SD fullname. Unregister
        // the old instance (best effort) so browsers do not keep showing the
        // previous name until its TTL expires.
        if new_fullname != old_fullname
            && let Err(error) = self.daemon.unregister(&old_fullname)
        {
            tracing::debug!(%error, old = %old_fullname, "could not unregister previous mDNS instance after rename");
        }

        let mut state = lock_state(&self.state);
        state.txt = txt;
        info.get_fullname().clone_into(&mut state.fullname);
        state.instance_label = instance_name_unescaped(info.get_fullname());
        info.get_hostname().clone_into(&mut state.hostname);
        state.name_conflict = false;
        drop(state);

        // Keep every legacy advertisement in lockstep with the primary
        // display name, pairing mode and other TXT metadata.
        for alias in &self.compat_advertisers {
            if let Some(version) = alias.compat_version {
                let mut legacy = alias_template.clone();
                legacy.protocol_version = version;
                alias.update(legacy)?;
            }
        }
        Ok(())
    }

    /// Fullname currently advertised, including any conflict-resolution suffix.
    #[must_use]
    pub fn fullname(&self) -> String {
        lock_state(&self.state).fullname.clone()
    }

    /// Current TXT metadata (including pairing mode).
    #[must_use]
    pub fn txt(&self) -> DiscoveryTxt {
        lock_state(&self.state).txt.clone()
    }

    /// Stable server identity this advertisement belongs to.
    #[must_use]
    pub const fn server_id(&self) -> ServerId {
        self.server_id
    }

    /// SRV port being advertised.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Snapshot of the advertised fullname, hostname, local addresses, and
    /// conflict/error diagnostics.
    #[must_use]
    pub fn status(&self) -> AdvertiserStatus {
        let state = lock_state(&self.state);
        AdvertiserStatus {
            fullname: state.fullname.clone(),
            instance_label: state.instance_label.clone(),
            hostname: state.hostname.clone(),
            name_conflict: state.name_conflict,
            local_addresses: state.local_addresses.iter().copied().collect(),
            last_error: state.last_error.clone(),
        }
    }

    /// Unregister the service, send goodbyes, and shut down the mDNS daemon.
    ///
    /// Idempotent; both steps are bounded by a short timeout so shutdown cannot
    /// hang. Calling this is preferred over relying on `Drop` because it waits
    /// for the goodbye to be sent and the daemon thread to exit.
    ///
    /// # Errors
    ///
    /// Currently always returns `Ok(())`; daemon errors during shutdown are
    /// logged and treated as non-fatal. The `Result` keeps the signature stable
    /// for callers.
    pub async fn shutdown(&self) -> Result<(), DiscoveryError> {
        if self.closed.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        let fullname = self.fullname();
        match self.daemon.unregister(&fullname) {
            Ok(receiver) => {
                let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, receiver.recv_async()).await;
            }
            Err(err) => tracing::debug!(%err, "mDNS unregister skipped during shutdown"),
        }
        match self.daemon.shutdown() {
            Ok(receiver) => {
                let _ = tokio::time::timeout(SHUTDOWN_TIMEOUT, receiver.recv_async()).await;
            }
            Err(err) => tracing::debug!(%err, "mDNS daemon shutdown skipped"),
        }
        for alias in &self.compat_advertisers {
            Box::pin(alias.shutdown()).await?;
        }
        Ok(())
    }
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // Best effort: queue the goodbye and daemon exit, then let the daemon
        // thread finish on its own. `shutdown()` is the graceful path.
        let fullname = self.fullname();
        let _ = self.daemon.unregister(&fullname);
        let _ = self.daemon.shutdown();
    }
}

fn lock_state(state: &Mutex<AdvertiserState>) -> MutexGuard<'_, AdvertiserState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn build_service_info(
    txt: &DiscoveryTxt,
    instance_label: &str,
    port: u16,
    options: DiscoveryOptions,
    compat_version: Option<u16>,
) -> Result<ServiceInfo, DiscoveryError> {
    let host = match compat_version {
        Some(version) => legacy_host_name(txt.server_id, version),
        None => mdns_host_name(txt.server_id),
    };
    let properties = txt.to_properties();
    let mut info = ServiceInfo::new(
        MDNS_SERVICE_TYPE,
        instance_label,
        &host,
        (),
        port,
        &properties[..],
    )?
    .enable_addr_auto();
    info.set_host_ttl(options.host_ttl_secs)?;
    info.set_other_ttl(options.other_ttl_secs)?;
    Ok(info)
}

fn legacy_instance_label(txt: &DiscoveryTxt, version: u16) -> String {
    let simple = txt.server_id.as_uuid().simple().to_string();
    let suffix = format!(" [{}] v{version}", &simple[..8]);
    let budget = MAX_INSTANCE_LABEL_BYTES.saturating_sub(suffix.len());
    let mut base = String::new();
    for ch in txt.name.as_str().chars() {
        if base.len() + ch.len_utf8() > budget {
            break;
        }
        base.push(ch);
    }
    let base = base.trim_end();
    let base = if base.is_empty() { "StreamDeck" } else { base };
    format!("{base}{suffix}")
}

fn legacy_host_name(server_id: ServerId, version: u16) -> String {
    let simple = server_id.as_uuid().simple().to_string();
    format!("sd-v{version}-{simple}.local.")
}

fn spawn_monitor(receiver: Receiver<DaemonEvent>, state: Arc<Mutex<AdvertiserState>>) {
    let spawned = std::thread::Builder::new()
        .name("sd-mdns-monitor".to_owned())
        .spawn(move || monitor_loop(&receiver, &state));
    if let Err(err) = spawned {
        tracing::warn!(%err, "could not spawn the mDNS monitor thread");
    }
}

fn monitor_loop(receiver: &Receiver<DaemonEvent>, state: &Mutex<AdvertiserState>) {
    while let Ok(event) = receiver.recv() {
        match event {
            DaemonEvent::IpAdd(ip) => {
                lock_state(state).local_addresses.insert(ip);
            }
            DaemonEvent::IpDel(ip) => {
                lock_state(state).local_addresses.remove(&ip);
            }
            DaemonEvent::NameChange(change) => {
                let service_rename = is_service_fullname(&change.new_name);
                {
                    let mut guard = lock_state(state);
                    guard.name_conflict = true;
                    if service_rename {
                        guard.fullname.clone_from(&change.new_name);
                        guard.instance_label = instance_name_unescaped(&change.new_name);
                    } else {
                        guard.hostname.clone_from(&change.new_name);
                    }
                }
                tracing::warn!(
                    original = %change.original,
                    new_name = %change.new_name,
                    rr_type = ?change.rr_type,
                    interface = %change.intf_name,
                    "mDNS name conflict resolved by renaming"
                );
            }
            DaemonEvent::Error(err) => {
                lock_state(state).last_error = Some(err.to_string());
                tracing::warn!(%err, "mDNS daemon reported an error");
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use streamdeck_protocol::{
        CertificateFingerprint, DisplayName, PROTOCOL_VERSION, PairingMode, ServerPlatform,
        TransportProtocol,
    };

    fn sample_txt() -> DiscoveryTxt {
        DiscoveryTxt {
            server_id: ServerId::new(),
            name: DisplayName::new("Studio PC").expect("display name"),
            protocol_version: PROTOCOL_VERSION,
            protocol: TransportProtocol::Quic,
            fingerprint: CertificateFingerprint::from_bytes([0xab; 32]),
            pairing: PairingMode::Pin,
            platform: ServerPlatform::Windows,
        }
    }

    #[test]
    fn default_options_match_research_defaults() {
        let options = DiscoveryOptions::default();
        assert_eq!(options.host_ttl_secs, 60);
        assert_eq!(options.other_ttl_secs, 300);
        options.validate().expect("defaults are valid");
    }

    #[test]
    fn ttl_validation_rejects_out_of_range_values() {
        let too_small = DiscoveryOptions::new(9, 300).validate();
        assert!(matches!(
            too_small,
            Err(DiscoveryError::InvalidTtl {
                field: "host_ttl_secs",
                value: 9,
                ..
            })
        ));

        let too_large = DiscoveryOptions::new(60, ServiceInfo::MAX_TTL + 1).validate();
        assert!(matches!(
            too_large,
            Err(DiscoveryError::InvalidTtl {
                field: "other_ttl_secs",
                ..
            })
        ));

        DiscoveryOptions::new(ServiceInfo::MIN_TTL, ServiceInfo::MAX_TTL)
            .validate()
            .expect("boundary TTLs are valid");
    }

    #[test]
    fn start_rejects_port_zero_before_touching_mdns() {
        let err = Advertiser::start(sample_txt(), 0, DiscoveryOptions::default())
            .expect_err("port zero must be rejected");
        assert!(matches!(err, DiscoveryError::InvalidPort(0)));
    }

    #[test]
    fn start_rejects_invalid_ttl_before_touching_mdns() {
        let err = Advertiser::start(sample_txt(), 41920, DiscoveryOptions::new(1, 300))
            .expect_err("invalid host TTL must be rejected");
        assert!(matches!(err, DiscoveryError::InvalidTtl { .. }));
    }

    #[test]
    fn legacy_aliases_have_distinct_valid_names_and_hosts() {
        let txt = sample_txt();
        let primary = mdns_instance_name(&txt.name, txt.server_id);
        let legacy = legacy_instance_label(&txt, 6);
        assert_ne!(legacy, primary);
        assert!(legacy.ends_with(" v6"));
        assert!(legacy.len() <= MAX_INSTANCE_LABEL_BYTES);
        assert_ne!(
            legacy_host_name(txt.server_id, 6),
            mdns_host_name(txt.server_id)
        );
        assert!(legacy_host_name(txt.server_id, 6).starts_with("sd-v6-"));
    }
}

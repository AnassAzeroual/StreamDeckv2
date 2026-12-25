//! Discovery cache and mDNS browser lifecycle.
//!
//! [`ServerCache`] is the pure merge/trust state machine: it consumes
//! [`DiscoveryEvent`]s, keys servers by [`ServerId`], keeps a short offline
//! grace period to avoid UI flicker, and detects identity problems:
//!
//! * a pinned fingerprint that differs from the advertised one
//!   ([`TrustState::FingerprintChanged`]) blocks automatic reconnection;
//! * the same [`ServerId`] advertised with two different fingerprints
//!   ([`TrustState::Conflict`]) is a security event;
//! * incompatible protocol versions are listed separately and never offered as
//!   connectable.
//!
//! [`DiscoveryManager`] owns the long-running `Browser` and forwards cache
//! changes as [`ClientEvent::ServersChanged`].

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use streamdeck_discovery::{
    Browser, BrowserConfig, DiscoveredServer, DiscoveryError, DiscoveryEvent,
};
use streamdeck_protocol::{
    CertificateFingerprint, DiscoveryTxt, DisplayName, PairingMode, ProfileId, ServerId,
    ServerPlatform,
};
use tokio::{sync::broadcast, task::JoinHandle};

use crate::{events::ClientEvent, storage::now_ms};

/// How long a removed service stays visible as online before flipping offline.
pub const OFFLINE_GRACE_MS: u64 = 8_000;

/// Trust state of a discovered server relative to stored pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustState {
    /// Never paired (or pinned fingerprint forgotten).
    Unpaired,
    /// Advertised fingerprint matches the stored pin.
    Paired,
    /// A pin exists but the advertised fingerprint changed — block auto-connect.
    FingerprintChanged,
    /// The same server ID was advertised with multiple fingerprints.
    Conflict,
}

/// One server visible to the picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    /// Server identity.
    pub server_id: ServerId,
    /// Display name.
    pub name: streamdeck_protocol::DisplayName,
    /// Server OS family.
    pub platform: ServerPlatform,
    /// Protocol version advertised in TXT.
    pub protocol_version: u16,
    /// Whether new clients need a pairing PIN.
    pub pairing: PairingMode,
    /// Advertised SHA-256 certificate fingerprint.
    pub fingerprint: CertificateFingerprint,
    /// DNS-SD full name (stable key for `verify`/removal).
    pub fullname: String,
    /// SRV target host.
    pub hostname: String,
    /// SRV port.
    pub port: u16,
    /// Candidate addresses (IPv4 preferred).
    pub addresses: Vec<IpAddr>,
    /// Human-readable instance label.
    pub instance_label: String,
    /// Online state after the removal grace period.
    pub online: bool,
    /// Last time the service was resolved (Unix ms).
    pub last_seen_ms: u64,
    /// Whether a stored pin exists for this server.
    pub paired: bool,
    /// Trust state relative to stored pins.
    pub trust: TrustState,
    /// True when multiple fingerprints were observed for the same server ID.
    pub fingerprint_conflict: bool,
    /// Last active profile selected for this server, if any.
    pub last_active_profile: Option<ProfileId>,
}

/// A service that could not be parsed or speaks an incompatible protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncompatibleServer {
    /// DNS-SD full name (if known).
    pub fullname: String,
    /// Display label (if known).
    pub instance_label: String,
    /// Server ID (if the TXT record was parseable).
    pub server_id: Option<ServerId>,
    /// Protocol version advertised by a parsed TXT record (`None` when the TXT
    /// record was malformed).
    pub protocol_version: Option<u16>,
    /// Human-readable reason.
    pub reason: String,
}

/// Snapshot of the discovery cache for the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerList {
    /// Online/offline known servers, sorted by name.
    pub servers: Vec<ServerEntry>,
    /// Incompatible services (not connectable).
    pub incompatible: Vec<IncompatibleServer>,
}

#[derive(Clone, Debug)]
struct CacheRecord {
    txt: DiscoveryTxt,
    fullname: String,
    /// Every DNS-SD fullname currently advertising this server (a dual
    /// protocol server has one alias per supported legacy version).
    live_fullnames: BTreeSet<String>,
    hostname: String,
    port: u16,
    addresses: Vec<IpAddr>,
    instance_label: String,
    online: bool,
    offline_since_ms: Option<u64>,
    last_seen_ms: u64,
    observed_fingerprints: Vec<CertificateFingerprint>,
}

impl CacheRecord {
    fn from_discovered(server: DiscoveredServer, now: u64) -> Self {
        let observed = vec![server.txt.fingerprint];
        Self {
            txt: server.txt,
            fullname: server.fullname.clone(),
            live_fullnames: BTreeSet::from([server.fullname]),
            hostname: server.hostname,
            port: server.port,
            addresses: sort_addresses(server.addresses),
            instance_label: server.instance_label,
            online: true,
            offline_since_ms: None,
            last_seen_ms: now,
            observed_fingerprints: observed,
        }
    }
}

/// Routing information for a discovered server, used by the supervisor before
/// each connection attempt.
#[derive(Clone, Debug)]
pub struct ServerRoute {
    /// Advertised TXT metadata (identity, fingerprint, pairing mode, name).
    pub txt: DiscoveryTxt,
    /// DNS-SD full name.
    pub fullname: String,
    /// Candidate addresses.
    pub addresses: Vec<IpAddr>,
    /// SRV port.
    pub port: u16,
}

fn sort_addresses(mut addresses: Vec<IpAddr>) -> Vec<IpAddr> {
    addresses.sort_by_key(|address| match address {
        IpAddr::V4(_) => 0,
        IpAddr::V6(_) => 1,
    });
    addresses.dedup();
    addresses
}

/// Pure discovery merge/trust cache. Deterministic and unit-testable without
/// mDNS; [`DiscoveryManager`] drives it from real events.
#[derive(Clone, Debug, Default)]
pub struct ServerCache {
    records: BTreeMap<ServerId, CacheRecord>,
    incompatible: Vec<IncompatibleServer>,
}

impl ServerCache {
    /// Empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply one discovery event. Returns `true` when the UI-visible list may
    /// have changed.
    pub fn apply(&mut self, event: DiscoveryEvent, now: u64) -> bool {
        match event {
            DiscoveryEvent::Resolved(server) => self.apply_resolved(server, now),
            DiscoveryEvent::Removed {
                fullname,
                server_id,
            } => self.apply_removed(&fullname, server_id, now),
            DiscoveryEvent::Incompatible {
                fullname,
                instance_label,
                server_id,
                protocol_version,
                reason,
            } => {
                self.incompatible.retain(|entry| entry.fullname != fullname);
                self.incompatible.push(IncompatibleServer {
                    fullname,
                    instance_label,
                    server_id,
                    protocol_version,
                    reason,
                });
                true
            }
            DiscoveryEvent::Error { .. } => false,
        }
    }

    fn apply_resolved(&mut self, server: DiscoveredServer, now: u64) -> bool {
        let took_over_incompatible = {
            let before = self.incompatible.len();
            let server_id = server.txt.server_id;
            self.incompatible.retain(|entry| {
                entry.fullname != server.fullname && entry.server_id != Some(server_id)
            });
            before != self.incompatible.len()
        };
        let id = server.txt.server_id;
        if let Some(record) = self.records.get_mut(&id) {
            if record.txt.name != server.txt.name {
                // A rename retires all previous instance labels. Old removal
                // events for those labels must not affect the new instances.
                record.live_fullnames.clear();
            }
            record.live_fullnames.insert(server.fullname.clone());
            if record.txt.fingerprint != server.txt.fingerprint {
                if !record
                    .observed_fingerprints
                    .contains(&record.txt.fingerprint)
                {
                    record.observed_fingerprints.push(record.txt.fingerprint);
                }
                if !record
                    .observed_fingerprints
                    .contains(&server.txt.fingerprint)
                {
                    record.observed_fingerprints.push(server.txt.fingerprint);
                }
            }
            // A dual-protocol server advertises the same id once per legacy
            // protocol (for old clients that only accept their exact `pv`).
            // This client treats both advertisements as the same server and
            // keeps the highest advertised version for display. The actual
            // session version comes from ALPN negotiation.
            let advertised_version = record.txt.protocol_version.max(server.txt.protocol_version);
            record.txt = server.txt;
            record.txt.protocol_version = advertised_version;
            record.fullname = server.fullname;
            record.hostname = server.hostname;
            record.port = server.port;
            record.addresses = sort_addresses(server.addresses);
            record.instance_label = server.instance_label;
            record.online = true;
            record.offline_since_ms = None;
            record.last_seen_ms = now;
        } else {
            self.records
                .insert(id, CacheRecord::from_discovered(server, now));
        }
        let _ = took_over_incompatible;
        true
    }

    fn apply_removed(&mut self, fullname: &str, server_id: Option<ServerId>, now: u64) -> bool {
        let before = self.incompatible.len();
        self.incompatible.retain(|entry| entry.fullname != fullname);
        let mut changed = before != self.incompatible.len();

        let id = server_id.or_else(|| {
            self.records
                .iter()
                .find(|(_, record)| record.live_fullnames.contains(fullname))
                .map(|(id, _)| *id)
        });
        let Some(id) = id else {
            return changed;
        };
        let Some(record) = self.records.get_mut(&id) else {
            return changed;
        };
        // A dual-protocol server has multiple active fullnames. Removing one
        // alias must not take the server offline while another is still live.
        if !record.live_fullnames.remove(fullname) {
            return changed;
        }
        if let Some(survivor) = record.live_fullnames.iter().next() {
            if record.fullname == fullname {
                record.fullname = survivor.clone();
                changed = true;
            }
            return changed;
        }
        if record.online && record.offline_since_ms.is_none() {
            record.offline_since_ms = Some(now);
            changed = true;
        }
        changed
    }

    /// Flip servers offline once their removal grace period has elapsed.
    /// Returns `true` if any server changed state.
    pub fn sweep(&mut self, now: u64) -> bool {
        let mut changed = false;
        for record in self.records.values_mut() {
            if let Some(since) = record.offline_since_ms
                && now.saturating_sub(since) >= OFFLINE_GRACE_MS
                && record.online
            {
                record.online = false;
                record.offline_since_ms = None;
                changed = true;
            }
        }
        changed
    }

    /// Build the UI-facing list, computing trust from stored pins and active
    /// profile preferences.
    #[must_use]
    pub fn list(
        &self,
        pins: &BTreeMap<ServerId, CertificateFingerprint>,
        server_profiles: &BTreeMap<ServerId, ProfileId>,
    ) -> ServerList {
        let mut servers: Vec<ServerEntry> = self
            .records
            .iter()
            .map(|(server_id, record)| {
                let pinned = pins.get(server_id);
                let conflict = record.observed_fingerprints.len() > 1;
                let trust = if conflict {
                    TrustState::Conflict
                } else if let Some(pin) = pinned {
                    if *pin == record.txt.fingerprint {
                        TrustState::Paired
                    } else {
                        TrustState::FingerprintChanged
                    }
                } else {
                    TrustState::Unpaired
                };
                ServerEntry {
                    server_id: *server_id,
                    name: record.txt.name.clone(),
                    platform: record.txt.platform,
                    protocol_version: record.txt.protocol_version,
                    pairing: record.txt.pairing,
                    fingerprint: record.txt.fingerprint,
                    fullname: record.fullname.clone(),
                    hostname: record.hostname.clone(),
                    port: record.port,
                    addresses: record.addresses.clone(),
                    instance_label: record.instance_label.clone(),
                    online: record.online,
                    last_seen_ms: record.last_seen_ms,
                    paired: pinned.is_some(),
                    trust,
                    fingerprint_conflict: conflict,
                    last_active_profile: server_profiles.get(server_id).copied(),
                }
            })
            .collect();
        servers.sort_by(|left, right| {
            left.name
                .as_str()
                .to_ascii_lowercase()
                .cmp(&right.name.as_str().to_ascii_lowercase())
                .then(left.server_id.cmp(&right.server_id))
        });
        let mut incompatible = self.incompatible.clone();
        incompatible.sort_by(|left, right| {
            left.instance_label
                .to_ascii_lowercase()
                .cmp(&right.instance_label.to_ascii_lowercase())
                .then(left.fullname.cmp(&right.fullname))
        });
        ServerList {
            servers,
            incompatible,
        }
    }

    /// DNS-SD full name for a server, used to force a fresh resolution.
    #[must_use]
    pub fn fullname_for(&self, server_id: ServerId) -> Option<String> {
        self.records
            .get(&server_id)
            .map(|record| record.fullname.clone())
    }

    /// Connection routing data for a server.
    #[must_use]
    pub fn route(&self, server_id: ServerId) -> Option<ServerRoute> {
        self.records.get(&server_id).map(|record| ServerRoute {
            txt: record.txt.clone(),
            fullname: record.fullname.clone(),
            addresses: record.addresses.clone(),
            port: record.port,
        })
    }

    /// Advertised display name for a server.
    #[must_use]
    pub fn display_name(&self, server_id: ServerId) -> Option<DisplayName> {
        self.records
            .get(&server_id)
            .map(|record| record.txt.name.clone())
    }

    /// Apply a live PC rename received over the control/event stream.
    ///
    /// Updates the cached display name and instance label immediately so the
    /// header and Switch PC list reflect the new name without waiting for the
    /// next mDNS resolve. The DNS-SD fullname is refreshed when mDNS announces
    /// the renamed instance.
    ///
    /// Returns `true` when a cached server was updated.
    pub fn rename_server(&mut self, server_id: ServerId, name: DisplayName) -> bool {
        if let Some(record) = self.records.get_mut(&server_id) {
            record.instance_label = streamdeck_protocol::mdns_instance_name(&name, server_id);
            record.txt.name = name;
            true
        } else {
            false
        }
    }

    /// Clear all state (forget/test).
    pub fn clear(&mut self) {
        self.records.clear();
        self.incompatible.clear();
    }
}

/// Live mDNS browser feeding a [`ServerCache`].
pub struct DiscoveryManager {
    browser: Arc<Browser>,
    cache: Arc<Mutex<ServerCache>>,
    task: JoinHandle<()>,
}

impl fmt::Debug for DiscoveryManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiscoveryManager").finish_non_exhaustive()
    }
}

impl DiscoveryManager {
    /// Start browsing. Must be called from a Tokio runtime context.
    ///
    /// # Errors
    ///
    /// Returns [`DiscoveryError`] if the mdns-sd browser cannot be started.
    pub fn start(
        wifi_only: bool,
        event_tx: broadcast::Sender<ClientEvent>,
    ) -> Result<Self, DiscoveryError> {
        let (browser, mut receiver) =
            Browser::start(BrowserConfig::new().with_wifi_only(wifi_only))?;
        let cache = Arc::new(Mutex::new(ServerCache::new()));
        let cache_for_task = Arc::clone(&cache);
        let task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(1_000));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    event = receiver.recv() => {
                        let Some(event) = event else { break };
                        let changed = {
                            let mut guard = lock_cache(&cache_for_task);
                            guard.apply(event, now_ms())
                        };
                        if changed {
                            let _ = event_tx.send(ClientEvent::ServersChanged);
                        }
                    }
                    _ = ticker.tick() => {
                        let changed = {
                            let mut guard = lock_cache(&cache_for_task);
                            guard.sweep(now_ms())
                        };
                        if changed {
                            let _ = event_tx.send(ClientEvent::ServersChanged);
                        }
                    }
                }
            }
        });
        Ok(Self {
            browser: Arc::new(browser),
            cache,
            task,
        })
    }

    /// Shared cache handle (the supervisor reads addresses through it).
    #[must_use]
    pub fn cache(&self) -> Arc<Mutex<ServerCache>> {
        Arc::clone(&self.cache)
    }

    /// Ask mdns-sd to re-query a server's SRV/A/AAAA records.
    pub async fn verify(&self, server_id: ServerId) -> bool {
        let fullname = {
            let guard = lock_cache(&self.cache);
            guard.fullname_for(server_id)
        };
        match fullname {
            Some(fullname) => self.browser.verify(&fullname).await.is_ok(),
            None => false,
        }
    }

    /// Stop browsing and shut down the daemon.
    pub async fn shutdown(&self) {
        self.task.abort();
        let _ = self.browser.shutdown().await;
    }
}

impl Drop for DiscoveryManager {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub(crate) fn lock_cache(cache: &Arc<Mutex<ServerCache>>) -> MutexGuard<'_, ServerCache> {
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use streamdeck_protocol::{
        CertificateFingerprint, DiscoveryTxt, DisplayName, PROTOCOL_VERSION, PairingMode,
        ServerPlatform, TransportProtocol,
    };

    fn fp(byte: u8) -> CertificateFingerprint {
        CertificateFingerprint::from_bytes([byte; 32])
    }

    fn discovered(
        name: &str,
        id: ServerId,
        fingerprint: CertificateFingerprint,
        port: u16,
    ) -> DiscoveredServer {
        DiscoveredServer {
            txt: DiscoveryTxt {
                server_id: id,
                name: DisplayName::new(name).expect("name"),
                protocol_version: PROTOCOL_VERSION,
                protocol: TransportProtocol::Quic,
                fingerprint,
                pairing: PairingMode::Pin,
                platform: ServerPlatform::Windows,
            },
            fullname: format!("{name}._streamdeck._udp.local."),
            hostname: format!("sd-{id}.local."),
            port,
            addresses: vec![
                "192.168.1.20".parse().expect("v4"),
                "fe80::1".parse().expect("v6"),
            ],
            instance_label: name.to_owned(),
        }
    }

    #[test]
    fn resolved_servers_merge_by_id_and_update_addresses() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        assert!(cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            1_000
        ));
        assert!(cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig Renamed", id, fp(1), 41921)),
            2_000
        ));
        let list = cache.list(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(list.servers.len(), 1);
        assert_eq!(list.servers[0].name.as_str(), "Rig Renamed");
        assert_eq!(list.servers[0].port, 41921);
        assert_eq!(list.servers[0].addresses.len(), 2);
        assert!(matches!(list.servers[0].addresses[0], IpAddr::V4(_)));
        assert!(list.servers[0].online);
        assert_eq!(list.servers[0].trust, TrustState::Unpaired);
    }

    #[test]
    fn dual_protocol_advertisements_merge_to_one_server_at_highest_version() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        let mut current = discovered("Studio PC", id, fp(1), 41920);
        current.txt.protocol_version = 7;
        cache.apply(DiscoveryEvent::Resolved(current), 1_000);
        let mut legacy = discovered("Studio PC", id, fp(1), 41920);
        legacy.txt.protocol_version = 6;
        legacy.fullname = "Studio PC [legacy]".to_owned();
        cache.apply(DiscoveryEvent::Resolved(legacy), 1_100);
        let list = cache.list(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(list.servers.len(), 1);
        assert_eq!(list.servers[0].protocol_version, 7);
        assert!(list.incompatible.is_empty());
    }

    #[test]
    fn removing_one_dual_protocol_alias_keeps_the_server_online() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        let mut current = discovered("Studio PC", id, fp(1), 41920);
        current.txt.protocol_version = 7;
        current.fullname = "Studio PC [current]".to_owned();
        let current_fullname = current.fullname.clone();
        cache.apply(DiscoveryEvent::Resolved(current), 1_000);
        let mut legacy = discovered("Studio PC", id, fp(1), 41920);
        legacy.txt.protocol_version = 6;
        legacy.fullname = "Studio PC [legacy]".to_owned();
        let legacy_fullname = legacy.fullname.clone();
        cache.apply(DiscoveryEvent::Resolved(legacy), 1_100);

        assert!(cache.apply(
            DiscoveryEvent::Removed {
                fullname: legacy_fullname,
                server_id: Some(id),
            },
            2_000
        ));
        let list = cache.list(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(list.servers.len(), 1);
        assert!(list.servers[0].online);
        assert_eq!(list.servers[0].fullname, current_fullname);
        assert!(!cache.sweep(2_000 + OFFLINE_GRACE_MS));
        assert!(cache.list(&BTreeMap::new(), &BTreeMap::new()).servers[0].online);

        assert!(cache.apply(
            DiscoveryEvent::Removed {
                fullname: current_fullname,
                server_id: Some(id),
            },
            3_000
        ));
        assert!(cache.sweep(3_000 + OFFLINE_GRACE_MS));
        assert!(!cache.list(&BTreeMap::new(), &BTreeMap::new()).servers[0].online);
    }

    #[test]
    fn removal_is_delayed_by_grace_period() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            0,
        );
        let fullname = "Rig._streamdeck._udp.local.".to_owned();
        assert!(cache.apply(
            DiscoveryEvent::Removed {
                fullname: fullname.clone(),
                server_id: Some(id),
            },
            1_000
        ));
        // Still online inside the grace window.
        assert!(!cache.sweep(1_000 + OFFLINE_GRACE_MS - 1));
        assert!(cache.list(&BTreeMap::new(), &BTreeMap::new()).servers[0].online);
        // Grace elapsed → offline but retained for the picker/offline badge.
        assert!(cache.sweep(1_000 + OFFLINE_GRACE_MS));
        assert!(!cache.list(&BTreeMap::new(), &BTreeMap::new()).servers[0].online);

        // Re-resolution before grace keeps it online and clears the timer.
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            20_000,
        );
        assert!(cache.apply(
            DiscoveryEvent::Removed {
                fullname,
                server_id: Some(id)
            },
            21_000
        ));
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            21_500,
        );
        assert!(!cache.sweep(30_000));
        assert!(cache.list(&BTreeMap::new(), &BTreeMap::new()).servers[0].online);
    }

    #[test]
    fn pinned_fingerprint_mismatch_and_conflict_are_detected() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        let mut pins = BTreeMap::new();
        pins.insert(id, fp(2));

        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            1,
        );
        let list = cache.list(&pins, &BTreeMap::new());
        assert_eq!(list.servers[0].trust, TrustState::FingerprintChanged);
        assert!(list.servers[0].paired);
        assert!(!list.servers[0].fingerprint_conflict);

        // A second fingerprint for the same ID is a conflict, even with a pin.
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(2), 41920)),
            2,
        );
        let list = cache.list(&pins, &BTreeMap::new());
        assert_eq!(list.servers[0].trust, TrustState::Conflict);
        assert!(list.servers[0].fingerprint_conflict);

        // Pins that match the current fingerprint are Paired on a clean cache.
        let mut cache2 = ServerCache::new();
        cache2.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(2), 41920)),
            1,
        );
        let list = cache2.list(&pins, &BTreeMap::new());
        assert_eq!(list.servers[0].trust, TrustState::Paired);
        assert!(list.servers[0].paired);

        // No pin → Unpaired.
        let list = cache2.list(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(list.servers[0].trust, TrustState::Unpaired);
        assert!(!list.servers[0].paired);
    }

    #[test]
    fn incompatible_services_are_listed_and_cleared_on_resolution_or_removal() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        assert!(cache.apply(
            DiscoveryEvent::Incompatible {
                fullname: "Old._streamdeck._udp.local.".to_owned(),
                instance_label: "Old Rig".to_owned(),
                server_id: Some(id),
                protocol_version: Some(7),
                reason: "protocol version 2 unsupported".to_owned(),
            },
            1,
        ));
        let list = cache.list(&BTreeMap::new(), &BTreeMap::new());
        assert_eq!(list.incompatible.len(), 1);
        assert_eq!(list.servers.len(), 0);

        // A compatible resolution for the same server replaces the entry.
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Old Rig", id, fp(1), 41920)),
            2,
        );
        let list = cache.list(&BTreeMap::new(), &BTreeMap::new());
        assert!(list.incompatible.is_empty());
        assert_eq!(list.servers.len(), 1);

        // Removal clears matching incompatible entries.
        cache.apply(
            DiscoveryEvent::Incompatible {
                fullname: "Other._streamdeck._udp.local.".to_owned(),
                instance_label: "Other".to_owned(),
                server_id: None,
                protocol_version: None,
                reason: "malformed TXT".to_owned(),
            },
            3,
        );
        cache.apply(
            DiscoveryEvent::Removed {
                fullname: "Other._streamdeck._udp.local.".to_owned(),
                server_id: None,
            },
            4,
        );
        assert!(
            cache
                .list(&BTreeMap::new(), &BTreeMap::new())
                .incompatible
                .is_empty()
        );
    }

    #[test]
    fn active_profile_preference_is_reported_per_server() {
        let mut cache = ServerCache::new();
        let id = ServerId::new();
        let profile = ProfileId::new();
        cache.apply(
            DiscoveryEvent::Resolved(discovered("Rig", id, fp(1), 41920)),
            1,
        );
        let mut profiles = BTreeMap::new();
        profiles.insert(id, profile);
        let list = cache.list(&BTreeMap::new(), &profiles);
        assert_eq!(list.servers[0].last_active_profile, Some(profile));
        assert_eq!(
            cache.fullname_for(id).as_deref(),
            Some("Rig._streamdeck._udp.local.")
        );
        assert_eq!(cache.fullname_for(ServerId::new()), None);
    }
}

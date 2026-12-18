//! Small pure helpers shared by the advertiser and browser.
//!
//! Keeping address ordering, TXT extraction, and fullname classification here
//! makes them directly unit-testable without opening any sockets.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    str::FromStr,
};

use streamdeck_protocol::{MDNS_SERVICE_TYPE, ServerId};

/// Order resolved addresses for connection attempts.
///
/// IPv4 is preferred: the v1 client endpoint and server listener are IPv4, and
/// Android Wi-Fi commonly advertises link-local IPv6 addresses that are not
/// reachable without a scope. When no IPv4 address is present, sorted IPv6
/// addresses are returned as a fallback. Duplicates are removed.
pub(crate) fn order_addresses(
    v4: impl IntoIterator<Item = Ipv4Addr>,
    v6: impl IntoIterator<Item = Ipv6Addr>,
) -> Vec<IpAddr> {
    let mut v4: Vec<Ipv4Addr> = v4.into_iter().collect();
    v4.sort_unstable();
    v4.dedup();
    if !v4.is_empty() {
        return v4.into_iter().map(IpAddr::V4).collect();
    }
    let mut v6: Vec<Ipv6Addr> = v6.into_iter().collect();
    v6.sort_unstable();
    v6.dedup();
    v6.into_iter().map(IpAddr::V6).collect()
}

/// Extract a server ID from TXT pairs when the full TXT record cannot be parsed
/// (for example a future protocol version with different required keys).
///
/// This lets a [`crate::DiscoveryEvent::Removed`] event for an incompatible
/// server still carry its `ServerId` if the ID itself was readable.
pub(crate) fn extract_server_id(properties: &[(String, String)]) -> Option<ServerId> {
    properties
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("id"))
        .and_then(|(_, value)| ServerId::from_str(value.trim()).ok())
}

/// Whether `fullname` names a StreamDeck service instance rather than a host.
///
/// Service names look like `My PC [3f9a1c02]._streamdeck._udp.local.`, while a
/// hostname looks like `sd-3f9a1c02....local.`. Used to tell an instance-name
/// conflict rename from a hostname conflict rename in `DaemonEvent::NameChange`.
pub(crate) fn is_service_fullname(fullname: &str) -> bool {
    fullname
        .strip_suffix(MDNS_SERVICE_TYPE)
        .is_some_and(|prefix| prefix.ends_with('.'))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use streamdeck_protocol::{
        CertificateFingerprint, DiscoveryTxt, DisplayName, PROTOCOL_VERSION, PairingMode,
        ServerPlatform, TransportProtocol, mdns_host_name, mdns_instance_name, tls_server_name,
    };

    #[test]
    fn addresses_prefer_ipv4_sorted_and_deduplicated() {
        let v4 = [
            Ipv4Addr::new(192, 168, 1, 20),
            Ipv4Addr::new(10, 0, 0, 5),
            Ipv4Addr::new(192, 168, 1, 20),
        ];
        let v6 = [Ipv6Addr::LOCALHOST];
        let ordered = order_addresses(v4, v6);
        assert_eq!(
            ordered,
            vec![
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
            ]
        );
    }

    #[test]
    fn addresses_fall_back_to_sorted_ipv6() {
        let v6 = [
            Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 2),
            Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1),
        ];
        let ordered = order_addresses([], v6);
        assert_eq!(
            ordered,
            vec![
                IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1)),
                IpAddr::V6(Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 2)),
            ]
        );
    }

    #[test]
    fn service_fullname_detection_distinguishes_instances_from_hosts() {
        assert!(is_service_fullname(
            "My PC [3f9a1c02]._streamdeck._udp.local."
        ));
        assert!(is_service_fullname(
            "My PC (2) [3f9a1c02]._streamdeck._udp.local."
        ));
        assert!(!is_service_fullname("sd-3f9a1c02.local."));
        assert!(!is_service_fullname("_streamdeck._udp.local."));
        assert!(!is_service_fullname("foo.bar.local."));
    }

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
    fn txt_properties_round_trip_and_server_id_can_be_extracted() {
        let txt = sample_txt();
        let properties = txt.to_properties();
        assert_eq!(
            DiscoveryTxt::from_properties(properties.clone()).expect("parse TXT"),
            txt
        );
        assert_eq!(extract_server_id(&properties), Some(txt.server_id));
        assert_eq!(
            extract_server_id(&[("ID".to_owned(), txt.server_id.to_string())]),
            Some(txt.server_id)
        );
        assert_eq!(
            extract_server_id(&[("id".to_owned(), "not-a-uuid".to_owned())]),
            None
        );
        assert_eq!(extract_server_id(&[]), None);
    }

    #[test]
    fn incompatible_protocol_version_is_detected() {
        let mut txt = sample_txt();
        txt.protocol_version = PROTOCOL_VERSION + 1;
        let properties = txt.to_properties();
        let parsed = DiscoveryTxt::from_properties(properties.clone()).expect("parse TXT");
        let err = parsed
            .ensure_compatible()
            .expect_err("incompatible version");
        assert!(err.to_string().contains("protocol version"));
        // The ID is still recoverable for a later Removed event.
        assert_eq!(extract_server_id(&properties), Some(txt.server_id));
    }

    #[test]
    fn naming_helpers_keep_the_id_suffix_and_wire_limits() {
        let id = ServerId::new();
        let simple = id.as_uuid().simple().to_string();
        let name = DisplayName::new("Studio PC").expect("display name");
        let instance = mdns_instance_name(&name, id);
        assert!(instance.starts_with("Studio PC ["));
        assert!(instance.ends_with(&format!("[{}]", &simple[..8])));
        // Not a trailing " (N)" that mdns-sd would treat as a conflict counter.
        assert!(!instance.ends_with(')'));
        assert!(instance.len() <= 63);

        let long = DisplayName::new("X".repeat(DisplayName::MAX_LEN)).expect("long name");
        let instance = mdns_instance_name(&long, id);
        assert!(instance.len() <= 63);
        assert!(instance.ends_with(&format!("[{}]", &simple[..8])));

        let host = mdns_host_name(id);
        assert!(host.starts_with("sd-"));
        assert!(host.ends_with(".local."));
        assert!(host.len() <= 255);

        let tls = tls_server_name(id);
        assert!(tls.ends_with(".streamdeck.local"));
        assert!(tls.len() <= 253);
    }
}

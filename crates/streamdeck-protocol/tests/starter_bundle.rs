//! Validates the checked-in starter profile bundle against the portable schema.
//!
//! Keeping this test in the protocol crate means profile schema changes cannot
//! silently break the sample that users import first.

use std::path::PathBuf;

use streamdeck_protocol::{PROFILE_SCHEMA_VERSION, ProfileBundle, ProfileFormat};

#[test]
fn starter_bundle_is_valid() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/profiles/starter.json");
    let json = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));

    let bundle = ProfileBundle::from_json(&json).expect("starter bundle must validate");
    assert_eq!(bundle.format, ProfileFormat::StreamDeckProfiles);
    assert_eq!(bundle.schema_version, PROFILE_SCHEMA_VERSION);
    assert_eq!(bundle.profiles.len(), 3);

    let expected = [
        ("Streaming 15", 3, 5),
        ("Studio 32", 4, 8),
        ("Control 40", 5, 8),
    ];
    for (profile, (name, columns, rows)) in bundle.profiles.iter().zip(expected) {
        assert_eq!(profile.name.as_str(), name);
        assert_eq!(profile.layout.columns(), columns);
        assert_eq!(profile.layout.rows(), rows);
        assert_eq!(profile.keys.len(), profile.layout.slot_count());
        assert!(
            profile
                .keys
                .iter()
                .any(|binding| binding.action_id.is_some())
        );
    }

    // 15-key profile binds 15 actions; 32/40 include demo.fail plus placeholders.
    assert_eq!(
        bundle.profiles[0]
            .keys
            .iter()
            .filter(|binding| binding.action_id.is_some())
            .count(),
        15
    );
    assert_eq!(
        bundle.profiles[1]
            .keys
            .iter()
            .filter(|binding| binding.action_id.is_some())
            .count(),
        16
    );
    assert_eq!(
        bundle.profiles[2]
            .keys
            .iter()
            .filter(|binding| binding.action_id.is_some())
            .count(),
        16
    );

    // Export must round-trip without validation drift.
    let exported = bundle.to_json_pretty().expect("re-export starter bundle");
    let reparsed = ProfileBundle::from_json(&exported).expect("export must validate");
    assert_eq!(reparsed, bundle);
}

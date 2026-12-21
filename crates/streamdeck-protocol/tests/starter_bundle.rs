//! Validates the checked-in starter profile bundle against the portable schema.
//!
//! Keeping this test in the protocol crate means profile schema changes cannot
//! silently break the sample that users import first.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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
        // Clean starter presets: layouts only, no demo keys/actions.
        assert!(
            profile.keys.is_empty(),
            "starter profiles must not bind demo actions"
        );
    }

    // Export must round-trip without validation drift.
    let exported = bundle.to_json_pretty().expect("re-export starter bundle");
    let reparsed = ProfileBundle::from_json(&exported).expect("export must validate");
    assert_eq!(reparsed, bundle);
}

//! Version parsing and comparison for release tags and compatibility checks.
//!
//! Semantics shared by every updater and the compatibility screen:
//!
//! * an optional leading `v`/`V` and surrounding whitespace are ignored;
//! * a `-prerelease` or `+build` suffix is ignored; only the numeric core is
//!   compared;
//! * the core is dot-separated decimal numbers (`major[.minor[.patch...]]`);
//!   missing trailing components count as `0` (so `0.4.1 > 0.4`);
//! * anything else (empty, non-numeric, negative, overflowing) is invalid;
//! * invalid versions never compare as newer, never satisfy a minimum, and
//!   release tags that are invalid are rejected instead of treated as up to
//!   date.

use std::cmp::Ordering;

/// Strip surrounding whitespace and a leading `v`/`V` from a release tag.
#[must_use]
pub fn normalize_version(tag: &str) -> String {
    tag.trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_owned()
}

/// Parse the numeric core into components, or `None` if invalid.
fn parse_version(value: &str) -> Option<Vec<u64>> {
    let normalized = normalize_version(value);
    let core = normalized.split(['-', '+']).next().unwrap_or(&normalized);
    let numbers = core
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    (!numbers.is_empty()).then_some(numbers)
}

/// Whether `tag` parses as a valid version.
#[must_use]
pub fn is_valid_version(tag: &str) -> bool {
    parse_version(tag).is_some()
}

fn compare(left: &[u64], right: &[u64]) -> Ordering {
    let length = left.len().max(right.len());
    for index in 0..length {
        let left_part = left.get(index).copied().unwrap_or(0);
        let right_part = right.get(index).copied().unwrap_or(0);
        match left_part.cmp(&right_part) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    Ordering::Equal
}

/// Whether `candidate` is a strictly newer version than `current`.
///
/// Invalid versions are never newer.
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(newer), Some(existing)) => compare(&newer, &existing) == Ordering::Greater,
        _ => false,
    }
}

/// Whether `version` is at least `minimum` (used for client compatibility).
///
/// Invalid versions do not satisfy the minimum.
#[must_use]
pub fn at_least(version: &str, minimum: &str) -> bool {
    match (parse_version(version), parse_version(minimum)) {
        (Some(actual), Some(required)) => compare(&actual, &required) != Ordering::Less,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_version_strips_prefix_and_whitespace() {
        assert_eq!(normalize_version(" v0.4.2 "), "0.4.2");
        assert_eq!(normalize_version("V1.0.0"), "1.0.0");
        assert_eq!(normalize_version("0.4.2"), "0.4.2");
    }

    #[test]
    fn is_newer_handles_patch_minor_and_prefixes() {
        assert!(is_newer("0.4.2", "0.4.1"));
        assert!(is_newer("v0.5.0", "0.4.9"));
        assert!(is_newer("0.4.1", "0.4"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.4.1", "0.4.1"));
        assert!(!is_newer("0.3.0", "0.4.1"));
        assert!(!is_newer("nope", "0.4.1"));
        assert!(!is_newer("0.4.1", "nope"));
    }

    #[test]
    fn is_newer_compares_numeric_core_across_suffixes() {
        // Pre-release/build suffixes are ignored: only the numeric core counts.
        assert!(is_newer("0.5.0-beta.1", "0.4.9"));
        assert!(!is_newer("0.5.0-beta.1", "0.5.0"));
        assert!(is_newer("0.4.1+build.7", "0.4.0"));
    }

    #[test]
    fn at_least_matches_and_orders_versions() {
        assert!(at_least("0.3.0", "0.3.0"));
        assert!(at_least("0.4.0", "0.3.0"));
        assert!(at_least("1.0.0", "0.9.9"));
        assert!(at_least("v0.4.2", "0.3.0"));
        assert!(at_least("0.3.0-rc1", "0.3.0"));
        assert!(!at_least("0.2.9", "0.3.0"));
        assert!(!at_least("not-a-version", "0.3.0"));
        assert!(!at_least("0.3.0", "not-a-version"));
    }

    #[test]
    fn validity_rejects_non_numeric_cores() {
        assert!(is_valid_version("0.4.5"));
        assert!(is_valid_version("v1"));
        assert!(!is_valid_version(""));
        assert!(!is_valid_version("v"));
        assert!(!is_valid_version("1.x.0"));
        assert!(!is_valid_version("-1.0"));
    }
}

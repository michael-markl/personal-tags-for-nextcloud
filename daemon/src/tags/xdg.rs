// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Linux tag attribute `user.xdg.tags`: tag names separated by commas.

use super::{TagSet, normalize};

/// The extended attribute file managers such as Dolphin use for tags.
pub const ATTRIBUTE: &str = "user.xdg.tags";

const SEPARATOR: char = ',';

/// Splits an attribute value into tag names, trimming whitespace around each.
pub fn parse(value: &[u8]) -> TagSet {
    let text = String::from_utf8_lossy(value);
    text.trim_end_matches('\0')
        .split(SEPARATOR)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(normalize)
        .collect()
}

/// Joins tag names into an attribute value.
pub fn format(tags: &TagSet) -> Vec<u8> {
    tags.iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(",")
        .into_bytes()
}

/// Whether the tag survives a round trip through the attribute.
pub fn is_storable(tag: &str) -> bool {
    !tag.is_empty() && !tag.contains(['\n', '\r', '\0', SEPARATOR]) && tag == tag.trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(tags: &[&str]) -> TagSet {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn parses_comma_separated_names() {
        assert_eq!(parse(b"Work, Q4 2026 ,,urgent\0"), set(&["Q4 2026", "Work", "urgent"]));
        assert_eq!(parse(b""), set(&[]));
    }

    #[test]
    fn round_trips_storable_tags() {
        let tags = set(&["R&D/2026", "Work", "\u{e9}cole"]);
        assert_eq!(parse(&format(&tags)), tags);
    }

    #[test]
    fn storable_excludes_separators_and_padding() {
        assert!(is_storable("Q4 2026"));
        assert!(!is_storable("a,b"));
        assert!(!is_storable(" padded"));
        assert!(!is_storable("padded "));
        assert!(!is_storable("a\nb"));
        assert!(!is_storable(""));
    }
}

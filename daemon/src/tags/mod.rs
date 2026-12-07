// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tag names, their validation, and their storage in local files.

pub mod local;
pub mod mac;
pub mod xdg;

use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

/// A set of tag names, ordered by byte value like the server orders them.
pub type TagSet = BTreeSet<String>;

/// The longest tag the server accepts, in bytes of UTF-8 after NFC normalization.
pub const MAX_TAG_BYTES: usize = 255;

/// Normalizes a tag to Unicode NFC, the form the server stores.
pub fn normalize(tag: &str) -> String {
    tag.nfc().collect()
}

/// Whether the server accepts the tag: not empty, at most 255 bytes, no line breaks or NUL.
///
/// Tags that fail this check can exist locally; the daemon leaves them untouched.
pub fn is_manageable(tag: &str) -> bool {
    let tag = normalize(tag);
    !tag.is_empty() && tag.len() <= MAX_TAG_BYTES && !tag.contains(['\n', '\r', '\0'])
}

/// Whether the tag can be stored in a local file on this platform.
pub fn is_storable_locally(tag: &str) -> bool {
    if cfg!(target_os = "macos") {
        mac::is_storable(tag)
    } else {
        xdg::is_storable(tag)
    }
}

/// Normalizes all tags to NFC.
pub fn normalize_all<'a>(tags: impl IntoIterator<Item = &'a str>) -> TagSet {
    tags.into_iter().map(normalize).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_to_nfc() {
        assert_eq!(normalize("e\u{0301}cole"), "\u{e9}cole");
    }

    #[test]
    fn manageable_matches_the_server_rules() {
        assert!(is_manageable("R&D/2026, Q1"));
        assert!(is_manageable(" padded "));
        assert!(is_manageable(&"a".repeat(MAX_TAG_BYTES)));
        assert!(!is_manageable(""));
        assert!(!is_manageable(&"a".repeat(MAX_TAG_BYTES + 1)));
        assert!(!is_manageable(&"\u{fc}".repeat(128)));
        assert!(!is_manageable("a\nb"));
        assert!(!is_manageable("a\rb"));
        assert!(!is_manageable("a\0b"));
    }

    #[test]
    fn length_is_checked_after_normalization() {
        // 127 times "u" plus a combining diaeresis is 381 bytes, but 254 bytes in NFC.
        assert!(is_manageable(&"u\u{0308}".repeat(127)));
    }

    #[test]
    fn tag_sets_order_by_bytes() {
        let set = normalize_all(["b", "B", "\u{e4}", "a"]);
        assert_eq!(set.into_iter().collect::<Vec<_>>(), ["B", "a", "b", "\u{e4}"]);
    }
}

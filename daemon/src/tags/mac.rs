// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The macOS Finder tag attribute: a binary property list holding an array of strings, each
//! `name` or `name\ncolor`.

use super::{TagSet, normalize};
use std::io::Cursor;

/// The extended attribute Finder uses for tags.
pub const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";

const COLOR_SEPARATOR: char = '\n';

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum MacTagError {
    /// The attribute is not an array of strings; it must not be overwritten.
    #[error("the tag attribute has an unknown format")]
    UnknownFormat,
}

/// Decodes the attribute into its raw entries, including colors.
pub fn decode(value: &[u8]) -> Result<Vec<String>, MacTagError> {
    let parsed = plist::Value::from_reader(Cursor::new(value)).map_err(|_| MacTagError::UnknownFormat)?;
    let plist::Value::Array(items) = parsed else {
        return Err(MacTagError::UnknownFormat);
    };
    items
        .into_iter()
        .map(|item| match item {
            plist::Value::String(entry) => Ok(entry),
            _ => Err(MacTagError::UnknownFormat),
        })
        .collect()
}

/// Encodes raw entries as a binary property list.
pub fn encode(entries: &[String]) -> Vec<u8> {
    let value = plist::Value::Array(entries.iter().cloned().map(plist::Value::String).collect());
    let mut bytes = Vec::new();
    value
        .to_writer_binary(&mut bytes)
        .expect("writing to memory cannot fail");
    bytes
}

/// The tag name of an entry, without its color.
pub fn tag_name(entry: &str) -> String {
    normalize(entry.split_once(COLOR_SEPARATOR).map_or(entry, |(name, _)| name))
}

/// The tag names of decoded entries.
pub fn tag_names(entries: &[String]) -> TagSet {
    entries
        .iter()
        .map(|entry| tag_name(entry))
        .filter(|name| !name.is_empty())
        .collect()
}

/// The entries to write so that the attribute holds exactly `tags`.
///
/// Entries of tags that stay are kept as they are, colors included; new tags get no color.
pub fn merge(existing: &[String], tags: &TagSet) -> Vec<String> {
    let mut written = TagSet::new();
    let mut entries = Vec::new();
    for entry in existing {
        let name = tag_name(entry);
        if tags.contains(&name) && written.insert(name) {
            entries.push(entry.clone());
        }
    }
    for tag in tags {
        if written.insert(tag.clone()) {
            entries.push(tag.clone());
        }
    }
    entries
}

/// Whether the tag survives a round trip through the attribute.
pub fn is_storable(tag: &str) -> bool {
    !tag.is_empty() && !tag.contains(['\n', '\r', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(tags: &[&str]) -> TagSet {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    fn strings(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| entry.to_string()).collect()
    }

    #[test]
    fn round_trips_entries_with_colors() {
        let entries = strings(&["Red\n6", "Work", "Blue\n4"]);
        assert_eq!(decode(&encode(&entries)).unwrap(), entries);
        assert_eq!(tag_names(&entries), set(&["Blue", "Red", "Work"]));
    }

    #[test]
    fn merge_keeps_colors_of_remaining_tags() {
        let existing = strings(&["Red\n6", "Work", "Blue\n4"]);
        let merged = merge(&existing, &set(&["Blue", "New", "Red"]));
        assert_eq!(merged, strings(&["Red\n6", "Blue\n4", "New"]));
    }

    #[test]
    fn merge_drops_duplicate_entries() {
        let existing = strings(&["Red\n6", "Red\n2"]);
        assert_eq!(merge(&existing, &set(&["Red"])), strings(&["Red\n6"]));
    }

    #[test]
    fn merge_matches_names_in_nfc() {
        let existing = strings(&["e\u{0301}cole\n1"]);
        assert_eq!(merge(&existing, &set(&["\u{e9}cole"])), strings(&["e\u{0301}cole\n1"]));
    }

    #[test]
    fn rejects_unknown_formats() {
        assert_eq!(decode(b"not a plist"), Err(MacTagError::UnknownFormat));
        let mut dict = Vec::new();
        plist::Value::Dictionary(plist::Dictionary::new())
            .to_writer_binary(&mut dict)
            .unwrap();
        assert_eq!(decode(&dict), Err(MacTagError::UnknownFormat));
        let mut mixed = Vec::new();
        plist::Value::Array(vec![plist::Value::String("a".into()), plist::Value::Integer(1.into())])
            .to_writer_binary(&mut mixed)
            .unwrap();
        assert_eq!(decode(&mixed), Err(MacTagError::UnknownFormat));
    }

    #[test]
    fn decodes_xml_property_lists_too() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><array><string>Green
2</string></array></plist>"#;
        assert_eq!(decode(xml).unwrap(), strings(&["Green\n2"]));
    }

    #[test]
    fn storable_allows_commas_and_padding() {
        assert!(is_storable("a, b "));
        assert!(!is_storable("a\nb"));
    }
}

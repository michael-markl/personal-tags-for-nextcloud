// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Reading and writing the tags of a local file in the platform's attribute.

use super::{TagSet, mac, xdg};
use std::io;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum LocalTagError {
    /// The file system does not support extended attributes.
    #[error("extended attributes are not supported here")]
    Unsupported,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Mac(#[from] mac::MacTagError),
}

/// The attribute format used for tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `user.xdg.tags`, used on Linux.
    Xdg,
    /// Finder tags, used on macOS.
    Mac,
}

impl Format {
    /// The format of the platform the daemon runs on.
    pub fn native() -> Self {
        if cfg!(target_os = "macos") {
            Format::Mac
        } else {
            Format::Xdg
        }
    }

    fn attribute(self) -> &'static str {
        match self {
            Format::Xdg => xdg::ATTRIBUTE,
            Format::Mac => mac::ATTRIBUTE,
        }
    }

    /// Whether the tag survives a round trip through this format.
    pub fn is_storable(self, tag: &str) -> bool {
        match self {
            Format::Xdg => xdg::is_storable(tag),
            Format::Mac => mac::is_storable(tag),
        }
    }
}

fn map_error(error: io::Error) -> LocalTagError {
    match error.raw_os_error() {
        Some(code) if code == libc::ENOTSUP || code == libc::EOPNOTSUPP => LocalTagError::Unsupported,
        _ => LocalTagError::Io(error),
    }
}

/// The tags of a file, in NFC. A file without the attribute has no tags.
///
/// Symbolic links are not followed. Any error means the tags are unknown, never empty.
pub fn read(path: &Path, format: Format) -> Result<TagSet, LocalTagError> {
    let Some(value) = xattr::get(path, format.attribute()).map_err(map_error)? else {
        return Ok(TagSet::new());
    };
    Ok(match format {
        Format::Xdg => xdg::parse(&value),
        Format::Mac => mac::tag_names(&mac::decode(&value)?),
    })
}

/// Makes the file carry exactly `tags`.
///
/// On macOS the entries of tags that stay are kept with their colors, and an attribute in an
/// unknown format is never overwritten. An empty set removes the attribute.
pub fn write(path: &Path, tags: &TagSet, format: Format) -> Result<(), LocalTagError> {
    let attribute = format.attribute();
    let value = match format {
        Format::Xdg => xdg::format(tags),
        Format::Mac => {
            let existing = match xattr::get(path, attribute).map_err(map_error)? {
                Some(value) => mac::decode(&value)?,
                None => Vec::new(),
            };
            let entries = mac::merge(&existing, tags);
            if entries.is_empty() {
                Vec::new()
            } else {
                mac::encode(&entries)
            }
        }
    };
    if tags.is_empty() {
        return match xattr::remove(path, attribute) {
            Ok(()) => Ok(()),
            Err(error) if is_missing_attribute(&error) => Ok(()),
            Err(error) => Err(map_error(error)),
        };
    }
    xattr::set(path, attribute, &value).map_err(map_error)
}

#[cfg(target_os = "macos")]
const MISSING_ATTRIBUTE: i32 = libc::ENOATTR;
#[cfg(not(target_os = "macos"))]
const MISSING_ATTRIBUTE: i32 = libc::ENODATA;

fn is_missing_attribute(error: &io::Error) -> bool {
    error.raw_os_error() == Some(MISSING_ATTRIBUTE)
}

/// Whether the file system at `directory` stores tags.
pub fn is_supported(directory: &Path, format: Format) -> bool {
    let probe = directory.join(".personal-tags-probe");
    let supported = std::fs::write(&probe, b"").is_ok()
        && write(&probe, &TagSet::from(["probe".to_string()]), format).is_ok()
        && read(&probe, format).map(|tags| tags.contains("probe")).unwrap_or(false);
    let _ = std::fs::remove_file(&probe);
    supported
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(tags: &[&str]) -> TagSet {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    fn temp_file() -> Option<(tempfile::TempDir, std::path::PathBuf)> {
        let dir = tempfile::tempdir().unwrap();
        if !is_supported(dir.path(), Format::Xdg) {
            eprintln!("skipping: no user extended attributes in {}", dir.path().display());
            return None;
        }
        let path = dir.path().join("file.txt");
        std::fs::write(&path, b"content").unwrap();
        Some((dir, path))
    }

    #[test]
    fn file_without_attribute_has_no_tags() {
        let Some((_dir, path)) = temp_file() else { return };
        assert_eq!(read(&path, Format::Xdg).unwrap(), set(&[]));
    }

    #[test]
    fn writes_and_reads_tags() {
        let Some((_dir, path)) = temp_file() else { return };
        write(&path, &set(&["Work", "Q4 2026"]), Format::Xdg).unwrap();
        assert_eq!(read(&path, Format::Xdg).unwrap(), set(&["Q4 2026", "Work"]));
        assert_eq!(xattr::get(&path, xdg::ATTRIBUTE).unwrap().unwrap(), b"Q4 2026,Work");
    }

    #[test]
    fn writing_no_tags_removes_the_attribute() {
        let Some((_dir, path)) = temp_file() else { return };
        write(&path, &set(&["a"]), Format::Xdg).unwrap();
        write(&path, &set(&[]), Format::Xdg).unwrap();
        assert_eq!(xattr::get(&path, xdg::ATTRIBUTE).unwrap(), None);
        write(&path, &set(&[]), Format::Xdg).unwrap();
    }

    #[test]
    fn mac_format_keeps_colors_on_disk() {
        let Some((_dir, path)) = temp_file() else { return };
        // Linux allows only user.* attributes, so this exercises the logic through a user.* stand-in.
        let attribute = "user.test.mac-tags";
        xattr::set(&path, attribute, &mac::encode(&["Red\n6".into(), "Old".into()])).unwrap();
        let existing = mac::decode(&xattr::get(&path, attribute).unwrap().unwrap()).unwrap();
        let merged = mac::merge(&existing, &set(&["New", "Red"]));
        xattr::set(&path, attribute, &mac::encode(&merged)).unwrap();
        assert_eq!(
            mac::decode(&xattr::get(&path, attribute).unwrap().unwrap()).unwrap(),
            vec!["Red\n6", "New"]
        );
    }

    #[test]
    fn missing_file_is_an_error_not_an_empty_set() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(&dir.path().join("missing"), Format::Xdg).is_err());
    }
}

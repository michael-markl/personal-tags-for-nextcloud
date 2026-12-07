// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Whether a path still refers to the same file or to one that replaced it.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Identifies a file across renames of its path; changes when the file is replaced.
///
/// Tagging tools change the tag attribute in place, which keeps the identity. Downloads and editors
/// that save by renaming a new file over the old one change it. The birth time, where the file
/// system records it, guards against inode numbers being reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub birth_nanos: Option<i128>,
}

impl FileIdentity {
    /// The identity of the file at `path`, not following symbolic links.
    pub fn of(path: &Path) -> io::Result<Self> {
        let metadata = std::fs::symlink_metadata(path)?;
        let birth_nanos = metadata
            .created()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos() as i128);
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            birth_nanos,
        })
    }

    /// A stable text form for storage.
    pub fn encode(&self) -> String {
        match self.birth_nanos {
            Some(birth) => format!("{}:{}:{}", self.device, self.inode, birth),
            None => format!("{}:{}:-", self.device, self.inode),
        }
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut parts = text.split(':');
        let device = parts.next()?.parse().ok()?;
        let inode = parts.next()?.parse().ok()?;
        let birth_nanos = match parts.next()? {
            "-" => None,
            birth => Some(birth.parse().ok()?),
        };
        parts.next().is_none().then_some(Self {
            device,
            inode,
            birth_nanos,
        })
    }
}

/// Whether file identities on the file system holding `path` can be trusted.
///
/// Network and FUSE file systems may invent inode numbers or change them between mounts. On those
/// the daemon only removes tags under stricter conditions.
pub fn identities_trustworthy(path: &Path) -> bool {
    !is_network_or_fuse(path).unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn is_network_or_fuse(path: &Path) -> Option<bool> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    const NFS: i64 = 0x6969;
    const SMB: i64 = 0x517b;
    const CIFS: i64 = 0xff53_4d42;
    const SMB2: i64 = 0xfe53_4d42;
    const FUSE: i64 = 0x6573_5546;
    const AFS: i64 = 0x5346_414f;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c_path` is a valid NUL-terminated string and `stat` is a properly sized buffer.
    if unsafe { libc::statfs(c_path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    #[allow(clippy::unnecessary_cast)]
    let kind = stat.f_type as i64;
    Some(matches!(kind, NFS | SMB | CIFS | SMB2 | FUSE | AFS))
}

#[cfg(target_os = "macos")]
fn is_network_or_fuse(path: &Path) -> Option<bool> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c_path` is a valid NUL-terminated string and `stat` is a properly sized buffer.
    if unsafe { libc::statfs(c_path.as_ptr(), &mut stat) } != 0 {
        return None;
    }
    // SAFETY: the kernel fills f_fstypename with a NUL-terminated name.
    let name = unsafe { CStr::from_ptr(stat.f_fstypename.as_ptr()) }.to_string_lossy();
    Some(
        matches!(
            name.as_ref(),
            "nfs" | "smbfs" | "afpfs" | "webdav" | "macfuse" | "osxfuse" | "fuse-t"
        ) || name.contains("fuse"),
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn is_network_or_fuse(_path: &Path) -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_the_same_when_changed_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, b"one").unwrap();
        let before = FileIdentity::of(&path).unwrap();
        std::fs::write(&path, b"two").unwrap();
        assert_eq!(FileIdentity::of(&path).unwrap(), before);
    }

    #[test]
    fn changes_when_replaced_by_rename() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        let temp = dir.path().join(".a.~tmp");
        std::fs::write(&path, b"old").unwrap();
        let before = FileIdentity::of(&path).unwrap();
        std::fs::write(&temp, b"new").unwrap();
        std::fs::rename(&temp, &path).unwrap();
        assert_ne!(FileIdentity::of(&path).unwrap(), before);
    }

    #[test]
    fn survives_a_rename_of_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, b"x").unwrap();
        let before = FileIdentity::of(&path).unwrap();
        let moved = dir.path().join("b");
        std::fs::rename(&path, &moved).unwrap();
        assert_eq!(FileIdentity::of(&moved).unwrap(), before);
    }

    #[test]
    fn local_temporary_directories_are_trustworthy() {
        let dir = tempfile::tempdir().unwrap();
        assert!(identities_trustworthy(dir.path()));
    }

    #[test]
    fn round_trips_through_text() {
        for identity in [
            FileIdentity {
                device: 1,
                inode: 2,
                birth_nanos: Some(3),
            },
            FileIdentity {
                device: 1,
                inode: 2,
                birth_nanos: None,
            },
        ] {
            assert_eq!(FileIdentity::decode(&identity.encode()), Some(identity));
        }
        assert_eq!(FileIdentity::decode("1:2"), None);
        assert_eq!(FileIdentity::decode("1:2:3:4"), None);
        assert_eq!(FileIdentity::decode("x:2:3"), None);
    }
}

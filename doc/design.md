# Personal tags for Nextcloud: design

Status: draft for review.

> **Superseded for the client side.** Tag synchronization now lives in the
> desktop client itself (`desktop-client/` submodule, see its
> `doc/personal-tags.md`). The client keeps its sync database exclusively
> locked, so a separate daemon cannot see which files are being synced or map
> them to file IDs reliably. The server app sections below stay current; the
> [Daemon](#daemon) section describes the abandoned daemon.

Personal tags are labels on files that only their user sees, like Finder tags on macOS or
`user.xdg.tags` on Linux. This project makes them available everywhere a
user works with their Nextcloud files:

- a **Nextcloud server app** (`server-app/`, PHP and TypeScript) stores the
  tags and adds them to the Files web interface;
- a **sync daemon** (`daemon/`, Rust) runs next to the Nextcloud desktop
  client on Linux and macOS and keeps the tags of synced files in step with
  the server.

The desktop client keeps syncing file content. The daemon syncs only tags and
never touches content.

## Goals

- Tags are **per user**: a user's tags are visible only to that user, also on
  shared files.
- In the Files web interface, a user can see and edit the tags of a file,
  filter a folder listing by tag, open a view of all files with a given tag,
  and get the list of their visible tags.
- Tags set in Finder or a Linux file manager reach the server, and tags set
  elsewhere reach the local files, without user action.
- No tag is ever lost because of synchronization: a tag disappears only
  because a user removed it somewhere.

## Non-goals

- Tag colors. Finder colors stay on the local file and are preserved, but they
  are not synchronized.
- Tags shared between users. Nextcloud's collaborative tags (system tags)
  already cover that and are not touched.
- Windows, and macOS File Provider (virtual files) mode, in the first version.
  In File Provider mode macOS hands Finder tags to the File Provider extension
  itself, so the integration belongs there, not in a daemon.
- Nextcloud's legacy personal tags (`oc:tags`). They are not imported; the app
  starts with no tags.

## Overview

```
 Finder / file manager                                   Files web interface
          |  xattr                                                 |
          v                                                        v
 +------------------+   HTTPS (OCS API)   +-----------------------------------+
 |  personal-tags       | <-----------------> |  personal_tags server app             |
 |  daemon (Rust)   |                     |  - tag storage, change log        |
 +------------------+                     |  - OCS API, WebDAV property       |
   | reads (read-only)                    |  - Files app: filter, view, tab   |
   v                                      +-----------------------------------+
 desktop client config + sync database
```

## Tag model

- A tag is a non-empty string of at most 255 bytes of UTF-8, normalized to
  Unicode NFC, without line breaks, NUL or commas. Commas are excluded because
  `user.xdg.tags` on Linux is a comma-separated list.
- Tags are **stored and synchronized case-sensitively**: `Work` and `work` are
  different tags, and the daemon and the API always compare exactly. Only
  search and display in the web interface can be made case-insensitive (see
  "Case-insensitive search and display").
- An assignment is a triple (user, file, tag). A file is identified by its
  Nextcloud file ID, so tags follow a file through renames and moves.
- Some tags cannot be stored on every platform: `user.xdg.tags` trims its
  entries, so tags with leading or trailing spaces are not storable on Linux.
  Such tags stay on the server and are never removed because the local side
  lacks them (see "Reconciliation").

Finder may treat tag names case-insensitively in places, for example when
suggesting existing tags. That doesn't change the model: whatever names end up
in a file's attribute are synchronized as they are.

## Server app

### Storage

| Table | Columns | Purpose |
|---|---|---|
| `personal_tags_assignments` | `user_id`, `file_id`, `tag`, `tag_hash`, `tag_folded_hash` | the tags; unique over (`user_id`, `file_id`, `tag_hash`); indexes on (`user_id`, `tag_hash`), (`user_id`, `tag_folded_hash`) and (`file_id`) |
| `personal_tags_changes` | `user_id`, `file_id`, `revision` | the latest revision at which the tags of a file changed for a user; unique over (`user_id`, `file_id`); index on (`user_id`, `revision`) for the change feed |
| `personal_tags_counters` | `user_id`, `revision`, `purged_revision` | the latest revision handed out for a user, and up to which revision change records may have been purged |

Tags are compared through hashes, never through the `tag` column:

- `tag_hash` is the SHA-256 of the tag. The unique index and exact lookups use
  it, so comparisons are exact whatever the column's collation. Nextcloud
  creates its MySQL and MariaDB tables with `utf8mb4_bin`, but a server's
  default collation is often case-insensitive, which would otherwise make
  `Work` and `work` collide.
- `tag_folded_hash` is the SHA-256 of the tag's full Unicode case folding
  (`mb_convert_case($tag, MB_CASE_FOLD)`, then NFC), used for case-insensitive
  search. Only the hash is stored because folding can make a tag longer
  (`ß` becomes `ss`).

The test suite runs against SQLite, PostgreSQL and MariaDB.

Every change of a user's tags on a file, in one transaction:

1. increments the user's counter,
2. updates the assignments,
3. stores the new revision for (`user_id`, `file_id`) in `personal_tags_changes`.

Because only the latest revision per file is kept, the change log stays as
large as the number of tagged files, not the number of changes. A file whose
last tag was removed keeps its row, so clients learn about the removal.

### Change feed

`GET .../changes?since=<revision>&limit=<n>` returns the files whose tags
changed after `since`, ordered by revision, each with its full current tag
list, and the revision to continue from. `since=0` returns all tagged files,
which is how a client does its first full sync.

The revision to continue from is the last returned one, never the user's
counter: a change committed between reading the records and reading the
counter would otherwise be skipped. Revisions are handed out under a row lock
on the user's counter, so they are committed in order.

The feed covers the user's own tag data, also for files the user can no
longer access; it never contains other users' data.

### Push notifications

When the [notify_push](https://github.com/nextcloud/notify_push) app is
installed, the app also announces tag changes over its WebSocket, so clients
don't have to wait for their next poll. notify_push supports messages from
other apps: an app pushes an event to its `notify_custom` channel with a
target user, a message name and an optional JSON body, and notify_push sends
the text `<message> <body>` to that user's connected clients. Custom messages
are not debounced.

- After each request that changed tags, the app sends one message per affected
  user: `personal_tags_changed {"revision": <latest revision>}`. A request that
  changes many files still sends one message, not one per file.
- A client that already has that revision ignores the message, so a daemon
  that made the change itself does nothing extra.
- notify_push is optional. The app uses it only when notify_push is installed
  and enabled. Its queue class (`OCA\NotifyPush\Queue\IQueue`) is internal to
  notify_push, so the app checks that it exists and stays a soft dependency.
  Without notify_push, clients rely on polling alone.

Rows of files without tags may be purged after some time. A client whose
`since` is older than the oldest purge gets `410 Gone` and does a full sync.

The feed is what makes server-side changes visible to clients. Nextcloud does
not change ETags when tags change, so the desktop client's normal change
detection cannot see them; the app does not depend on it.

### API

OCS endpoints under `/ocs/v2.php/apps/personal_tags/api/v1`, all for the current
user:

| Method and path | Purpose |
|---|---|
| `GET /tags` | the visible tags, each with its number of files |
| `GET /tag-files?tag=&limit=&offset=` | the files with a tag, for the view; the tag is a query parameter because tag names may contain slashes |
| `GET /files/{fileId}/tags` | the tags of a file and its revision |
| `PATCH /files/{fileId}/tags` | body `{"add": [...], "remove": [...]}`; returns the new tags and revision |
| `POST /files/tags` | body `{"fileIds": [...]}`; the tags of several files at once |
| `GET /changes?since=&limit=` | the change feed; `410` if records after `since` were purged |
| `GET /settings`, `PUT /settings` | the user's case setting: `{"choice": "default" \| "on" \| "off"}` |
| `PUT /settings/default` | the admin default: `{"caseInsensitive": bool}`; admins only |

`PATCH` applies additions and removals atomically on the server. A client
therefore never has to send a full tag list based on a possibly outdated read,
and two clients that change different tags of the same file at the same time
cannot overwrite each other.

Every endpoint first checks that the user can access the file
(`IRootFolder::getUserFolder($user)->getFirstNodeById($fileId)`) and answers
`404` otherwise, so the API never confirms that an inaccessible file exists.

The app also adds a read-only WebDAV property,
`{https://github.com/michael-markl/personal-tags/ns}personal-tags`, holding the user's tags
of a file as a JSON array, through a Sabre plugin registered in
`appinfo/info.xml` (which requires the app type `dav`), with preloading for
folder listings. The
Files web interface reads tags through it. The app advertises its API version
as a capability, which the daemon checks.

### Visible tags

A tag is visible if at least one file the user can access has it. A user can
lose access to a tagged file, for example when a share is removed, so the
plain list of distinct tags is not enough. `GET /tags` checks for each tag the
user's files with that tag until it finds an accessible one.

A daily background job removes assignments of files that no longer exist in
the file cache, and change records of files without tags that are older than
30 days. Tags of files a user merely cannot access at the moment are kept,
because access can come back (a share is restored, an external storage is
reachable again).

### Case-insensitive search and display

The setting **"Case-insensitive tag search and display"** controls how the web
interface and its endpoints treat case. It never affects storage, the change
feed or the daemon.

- Admins set the default in the admin settings; it is off unless changed.
- Each user can choose "use the default", "on" or "off" in their personal
  settings. A user's choice overrides the default.

| | Setting off | Setting on |
|---|---|---|
| `GET /tags` | one entry per exact tag | one entry per case-folded tag, with all variants listed; shown under its most used variant (ties: the first in sort order); the count includes files with any variant |
| `GET /tags/{tag}/files`, list filter, "Personal tags" view | files with exactly this tag | files with any variant of this tag |
| Sidebar tab | a file's tags as stored | a file's tags as stored; adding a tag that differs only in case from one the file already has is treated as already present |
| Tag suggestions while typing | exact | variants grouped |

A file can carry two variants such as `Work` and `work`, for example when they
were set on different devices. The setting only changes how they are found and
grouped; both stay stored.

### File lifecycle

- **Deleted files:** assignments stay while a file is in the trash bin, since
  it keeps its file ID and can be restored. A listener on cache removal
  deletes them when the file is deleted for good.
- **Copies:** a copy gets a new file ID and no tags. If a local copy keeps its
  extended attributes, the daemon uploads them like any other new tag.
- **Users:** a listener removes all data of a deleted user.

### Files web interface

The app supports Nextcloud 33 and newer: Nextcloud 33 moved the Files app to
`@nextcloud/files` 4 and Vue 3, whose filter and sidebar APIs differ from
Nextcloud 32's. The integration uses the public frontend APIs of
`@nextcloud/files`, as the system tags app does for collaborative tags:

| Feature | API |
|---|---|
| tags in folder listings | `registerDavProperty()` |
| filter a listing by tag | `registerFileListFilter()` |
| "Personal tags" view with all files of a tag | `Navigation.register(new View(...))` |
| show and edit the tags of a file | `registerSidebarTab()` |

Details:

- The **filter** offers the visible tags. With case-insensitive display it
  matches a file if the file has any of the entry's variants, as returned by the
  server, so the browser never needs its own case folding.
- The **view** shows one virtual folder per visible tag. The Files app requires
  an ID for folders below a view's root; tag folders get a negative number
  derived from the tag name, which never clashes with file IDs.
- The **sidebar tab** adds and removes tags with `PATCH`. With case-insensitive
  display, adding a tag that differs only in case from one the file has does
  nothing. It is not shown on public share pages, since tags are personal.
- Page sizes are at most 500: Nextcloud's dispatcher rejects a controller
  parameter named `limit` above 500 with an empty `400`.

## Daemon

### Platforms

Linux and macOS in the first version. Windows could follow, but its blocker is
where tags would live, not the daemon: Windows has no general personal tags like
Finder tags or `user.xdg.tags`. The "Tags" property in Explorer
(System.Keywords) exists only for some file types and is stored inside the
file's content, so writing it would change content and trigger uploads. The
alternatives, an NTFS alternate data stream or a shell extension, need their
own user interface, and the desktop client on Windows usually uses virtual
files, which have no tag concept. File identities and the integration socket
(a named pipe) exist on Windows, so nothing in the design rules it out.

### Finding the synced folders

The daemon reads the desktop client's configuration file
(`~/.config/Nextcloud/nextcloud.cfg` on Linux,
`~/Library/Preferences/Nextcloud/nextcloud.cfg` on macOS; to be confirmed for
all packaging variants). It is in INI format:

- `[Accounts]` holds one group per account with `url` and `dav_user`;
- each account has `Folders` and `FoldersWithPlaceholders` subgroups with one
  entry per sync folder: `localPath`, `journalPath`, `targetPath` and
  `virtualFilesMode`.

Folders with virtual files enabled are skipped in the first version.

### Mapping local files to file IDs

Each sync folder has a sync database (`.sync_*.db`, the `journalPath`). Its
`metadata` table maps a file's local path to `fileid`, which holds the
server's `oc:id`; its numeric prefix is the Nextcloud file ID. The daemon opens
the database read-only and reads `path`, `fileid`, `type` and `md5` (the ETag).
It skips virtual files and end-to-end encrypted files.

The database format is internal to the desktop client and can change between
versions. The daemon checks the schema at startup and stops syncing a folder,
with a clear message, if it doesn't recognize it.

### Logging in

The daemon cannot use the desktop client's stored credentials. `personal-tags
login` runs Login Flow v2 for each account in the client's configuration (the
user confirms in the browser), checks that the login belongs to the user the
client syncs, and stores the app password in the system keyring: Secret
Service on Linux, Keychain on macOS. On systems without a keyring,
`--credentials-file` keeps the passwords in a file that must have mode 600.

### Local storage of tags

| Platform | Attribute | Format |
|---|---|---|
| Linux | `user.xdg.tags` | comma-separated names |
| macOS | `com.apple.metadata:_kMDItemUserTags` | binary property list, an array of `"name\ncolor"` entries |

On macOS, writing merges with the existing entries: tags that stay keep their
color entry exactly as it was, new tags get no color, and an attribute in an
unknown format is never overwritten. This logic and its tests are ported from
the desktop client tag sync work (`src/libsync/filetags.cpp` there).

### State

The daemon keeps its own SQLite database (in `$XDG_STATE_HOME` on Linux,
`~/Library/Application Support` on macOS) with, per account and file ID:

- the **base**: the tags both sides last agreed on, or *unknown*;
- the **file identity** (see below) when the base was saved;
- the feed revision the account has been synced to, and the server's tags of
  each file as of that revision.

Keeping the server's tags locally means the daemon never needs to fetch them
per file: the change feed keeps them current, and every `PATCH` returns the
file's resulting tags. The account is pulled before any file is reconciled, so
the stored server tags are never older than the stored bases.

A **file identity** tells whether a path still refers to the same file or to
a file that replaced it:

| Platform | Identity |
|---|---|
| Linux | device, `st_ino`, and birth time where `statx` provides it |
| macOS | device, `st_ino`, `st_birthtime` |
| Windows (if ever supported) | volume serial number and NTFS file ID |

The desktop client relies on the same notion: it stores an inode per file and
uses `st_ino` on Linux and macOS and the NTFS file index on Windows. Tagging
tools change tags in place (`setxattr` on the same file), which keeps the
identity. Downloads and editors that save by writing a new file and renaming it
over the old one change it. The birth time guards against inode numbers being
reused after a delete and re-create.

On file systems where identities are not trustworthy, detected by file system
type (for example NFS, SMB/CIFS and some FUSE file systems), the daemon runs
in **strict mode** (see "Reconciliation").

### Detecting changes

- **Local:** inotify (`IN_ATTRIB`) on Linux and FSEvents (extended attribute
  changes) on macOS, debounced, plus a full scan at startup and periodically
  as a safety net (inotify watches are limited and events can be dropped).
- **Remote:** the change feed, fetched at startup, after reconnecting, and
  then:
  - **with notify_push:** whenever a `personal_tags_changed` message arrives with a
    newer revision. The daemon opens its own WebSocket to notify_push (the URL
    is in the server's capabilities) and logs in with its app password. It
    still polls every **15 minutes** as a safety net against missed messages.
  - **without notify_push:** every **60 seconds** by default, configurable
    down to 10 seconds. An empty poll is a single indexed query, so this is
    cheap; for comparison, the desktop client checks the root folder's ETag
    every 30 seconds.

  Each interval gets ±10 % random jitter so that many clients don't poll in
  lockstep. After errors, the daemon backs off exponentially up to 15 minutes.

### Coordination with the desktop client

While the desktop client syncs, files are replaced, created and renamed, and
the sync database lags behind the disk. When the client downloads a newer
version of a file, it first renames the downloaded temporary file over the
local file, which drops the extended attributes, and only afterwards writes the
new ETag to the sync database. The daemon must never mistake that window for a
user removing tags.

**Signal: the file manager integration socket.** The client runs a local
socket for its file manager integrations (Dolphin, Nautilus, Caja, Finder):
`$XDG_RUNTIME_DIR/Nextcloud/socket` on Linux; on macOS the file `s` in the
client's app group container, `~/Library/Group Containers/<team
ID>.com.nextcloud.desktopclient/` (from `socketApiSocketUrl()` in the client),
which the daemon finds by searching for that suffix because the team ID depends
on who signed the client; a named pipe on Windows. `--socket` overrides the
path, for example for branded clients. It broadcasts to every connected
listener:

- `STATUS:SYNC:<folder root>` when a sync run of a folder starts, and
  `STATUS:OK:…`, `STATUS:ERROR:…` and similar when it ends;
- `STATUS:<status>:<path>` per file while files are being synced;
- `UPDATE_VIEW:<folder root>`.

The daemon connects as a listener and:

- **holds back files the client reports as syncing**, and **defers** remote
  tag changes for them;
- processes deferred work when a file's status returns to `OK` and when a
  folder reports the end of its run;
- reconnects when the client restarts.

The protocol isn't formally documented, but the separately packaged file
manager integrations depend on it, so it changes rarely. The daemon logs
unknown messages and ignores them. Two other signals were considered and
rejected: the sync database has no "sync running" flag and the client keeps a
transaction open almost permanently, and probing its locks could stall the
client; the per-folder sync run log (`<app data>/<folder>_sync.log`, with
"Syncrun started" and "Syncrun finished" lines) has a fiddly file name mapping,
is rotated, and is an internal format.

**The socket is not the safety mechanism.** The daemon can start before the
client, messages can be missed while reconnecting, and the client can crash in
the middle of a run. Correctness rests on the file identity check in
"Reconciliation"; the socket makes the daemon's timing precise and avoids
needless work.

**Further rules:**

- **Temporary and excluded files are ignored.** The daemon applies the client's
  exclude list, including the hidden temporary files used for downloads.
- **Debounce.** A file is processed only after a few seconds without local
  events.
- **Files missing from the sync database** cannot be mapped to a file ID yet.
  They stay pending: a new local file's tags are uploaded once the client has
  uploaded it and its file ID appears; tags from the change feed for a file
  not yet downloaded are written once it is there.
- **The sync database file is watched.** When it changes, typically at the end
  of a sync run, pending files are retried.
- **Renames and moves** need no handling: state is keyed by file ID and the
  path is looked up again each time.
- **Conflicts:** the client renames the local file to a conflict name, which
  keeps its tags, and downloads the server version, which is a new file. The
  conflict copy is uploaded later as a new file with its own file ID, and the
  daemon uploads its tags then. The server version has a new identity, so its
  tags are restored from the server.
- **Reading the sync database during a run:** the daemon opens it read-only;
  in WAL mode it sees a consistent snapshot. If the client uses a rollback
  journal (it picks the mode depending on the file system), the daemon retries
  on "database busy".
- **The daemon's writes don't cause uploads:** changing an extended attribute
  doesn't change the modification time or size, which is what the client
  compares.

### Reconciliation

For each file whose local tags, remote tags or base differ, the daemon computes
the result per tag, ported from the desktop client tag sync work
(`FileTagReconciler` there):

| Base | Local | Remote | Result |
|---|---|---|---|
| has it | has it | has it | keep |
| has it | removed | has it | remove (removed locally) |
| has it | has it | removed | remove (removed remotely) |
| doesn't have it | added | — | keep |
| doesn't have it | — | added | keep |
| unknown | either side has it | | keep |

Rules that keep data safe:

- **Unknown base only adds.** On first sync, or when the state was lost, the
  result is the union of both sides.
- **Unreadable means skip.** If the local tags cannot be read, the file is
  skipped; it is never treated as having no tags.
- **Tags that cannot be stored locally** count as present locally, so they
  are never removed from the server because of the local platform.
- **Lost-tags guard: removals need the same file.** A tag missing locally
  counts as a local removal only if the file identity is the same as when the
  base was saved. If the file was replaced (by a download, a conflict, or an
  editor that saves by renaming a new file over the old one) and tags are
  missing, the base is treated as unknown: the tags are restored instead of
  being removed on the server.
- **Strict mode** (file systems with untrustworthy identities): a local
  removal is uploaded only when the file on disk matches the sync database's
  record (size and modification time) and has been unchanged for a while, and
  no sync run of its folder is in progress. Otherwise the daemon waits.
- **Server changes use `PATCH`** with the additions and removals only.
- **Local writes re-read first.** Just before writing, the daemon reads the
  local tags again; if they changed since the decision, it skips the write and
  reconciles again later.
- **The base is updated per tag from the actual final state**, so a partly
  failed run never records an agreement that didn't happen.

### Running

`daemon/packaging/install.sh` copies the binary to `~/.local/bin` and installs
a systemd user service (`personal-tags.service`, started with the graphical session,
where the Secret Service runs) on Linux, or a launchd agent
(`com.github.michael-markl.personal-tags`) on macOS. Both restart the daemon after
a failure, at most every 30 seconds, so it also starts working once the user
logs in with `personal-tags login`. Logs go to journald on Linux and to
`~/Library/Logs/personal-tags.log` on macOS; `PERSONAL_TAGS_LOG` sets the level.

### macOS specifics

- Finder tags are written with the existing entries merged, so colors stay.
  Tag names are compared in NFC, also if an entry is stored decomposed.
- File changes come from FSEvents through the `notify` crate, which reports
  extended attribute changes as metadata changes.
- Network and FUSE file systems (`nfs`, `smbfs`, `afpfs`, `webdav`, macFUSE)
  switch the daemon to strict mode.
- Not yet verified on a Mac: whether macOS asks the user before an unsandboxed
  process reads the client's app group container (recent macOS versions protect
  other apps' data), and a signed, notarized build. Without the socket the
  daemon still works safely; it just does not hold back files during sync runs.

### Continuous integration

`.github/workflows/ci.yml` runs on
pushes to `main`, tags `v*`, pull requests and on demand:

- **Daemon checks** on Linux and macOS: `cargo fmt --check`, Clippy with
  warnings as errors, and the tests.
- **Daemon builds**, uploaded as artifacts: Linux x86_64, Linux ARM64
  (cross-compiled on x86_64) and a universal macOS binary (Apple silicon and
  Intel, combined with `lipo`; unsigned). Each is packed by
  `daemon/packaging/package.sh` with the service files and `install.sh`.
- **App frontend**: tests, type check and build, then `server-app/scripts/package.sh`
  packs the app; uploaded as an artifact.
- **App PHP**: syntax check on the oldest and newest PHP that Nextcloud 33
  supports (8.2 and 8.5), the Nextcloud coding standard, and the PHPUnit suite
  against Nextcloud 33 and `master`, each on SQLite, PostgreSQL and MariaDB.

## Security and privacy

- All API endpoints check access to the file before reading or writing.
- Tags of one user are never returned to another user, also not through
  WebDAV properties on shared files.
- The daemon stores only an app password, in the system keyring, and the user
  can revoke it in the Nextcloud security settings.
- The daemon opens the desktop client's sync database read-only and never
  modifies files' content.

## Testing

- **Server app:** PHPUnit for storage, change feed, access checks and
  controllers, including inaccessible files and purged revisions; Vitest for
  the frontend; integration tests against a Nextcloud server in CI.
- **Daemon:** unit tests for tag encodings (including colors on macOS) and the
  reconciliation table, ported from the desktop client work; tests of the sync
  database reader against fixture databases from several client versions;
  end-to-end tests against a mock of the API.

## Milestones

1. Server app: storage, change feed and API, with tests (including exact tag
   comparison on all supported databases). *Done.*
2. Server app: Files web interface (property, filter, view, sidebar tab).
   *Done.*
3. Daemon: tag encodings and reconciliation, ported with tests. *Done.*
4. Daemon: config and sync database reader, login, state, file identities,
   local watching, integration socket listener, change feed; Linux first.
   *Done.*
5. Daemon on macOS; packaging (systemd unit, launchd agent, signed binary).
   *Done, except signing and notarization, which need an Apple developer
   account.*

## License

The whole repository is licensed under AGPL-3.0-or-later
([`LICENSES/AGPL-3.0-or-later.txt`](../LICENSES/AGPL-3.0-or-later.txt)).
Code ported from the desktop client is GPL-2.0-or-later there, which allows
relicensing under a later GPL version. Source files carry SPDX headers.

## Open questions

- None at the moment.

# File tags: design

Status: draft for review.

File tags are personal labels on files, like Finder tags on macOS or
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
 |  file-tags       | <-----------------> |  file_tags server app             |
 |  daemon (Rust)   |                     |  - tag storage, change log        |
 +------------------+                     |  - OCS API, WebDAV property       |
   | reads (read-only)                    |  - Files app: filter, view, tab   |
   v                                      +-----------------------------------+
 desktop client config + sync database
```

## Tag model

- A tag is a non-empty string of at most 255 bytes of UTF-8, normalized to
  Unicode NFC, without line breaks or NUL.
- Tags are **stored and synchronized case-sensitively**: `Work` and `work` are
  different tags, and the daemon and the API always compare exactly. Only
  search and display in the web interface can be made case-insensitive (see
  "Case-insensitive search and display").
- An assignment is a triple (user, file, tag). A file is identified by its
  Nextcloud file ID, so tags follow a file through renames and moves.
- Some tags cannot be stored on every platform: `user.xdg.tags` is a
  comma-separated list, so commas and leading or trailing spaces are not
  storable on Linux. Such tags stay on the server and are never removed
  because the local side lacks them (see "Reconciliation").

Finder may treat tag names case-insensitively in places, for example when
suggesting existing tags. That doesn't change the model: whatever names end up
in a file's attribute are synchronized as they are.

## Server app

### Storage

| Table | Columns | Purpose |
|---|---|---|
| `file_tags_assignments` | `user_id`, `file_id`, `tag`, `tag_folded` | the tags; unique over (`user_id`, `file_id`, `tag`); indexes on (`user_id`, `file_id`), (`user_id`, `tag`) and (`user_id`, `tag_folded`) |
| `file_tags_changes` | `user_id`, `file_id`, `revision` | the latest revision at which the tags of a file changed for a user; unique over (`user_id`, `file_id`); index on (`user_id`, `revision`) for the change feed |
| `file_tags_counters` | `user_id`, `revision` | the latest revision handed out for a user |

`tag_folded` holds the Unicode case folding of the tag
(`mb_convert_case($tag, MB_CASE_FOLD)`) for case-insensitive search. All
comparisons of `tag` must be exact on every database Nextcloud supports. In
particular, MySQL and MariaDB collations are often case-insensitive, which
would make `Work` and `work` collide in the unique index. Tests must cover
this on each database.

Every change of a user's tags on a file, in one transaction:

1. increments the user's counter,
2. updates the assignments,
3. stores the new revision for (`user_id`, `file_id`) in `file_tags_changes`.

Because only the latest revision per file is kept, the change log stays as
large as the number of tagged files, not the number of changes. A file whose
last tag was removed keeps its row, so clients learn about the removal.

### Change feed

`GET .../changes?since=<revision>&limit=<n>` returns the files whose tags
changed after `since`, ordered by revision, each with its full current tag
list, and the revision to continue from. `since=0` returns all tagged files,
which is how a client does its first full sync.

### Push notifications

When the [notify_push](https://github.com/nextcloud/notify_push) app is
installed, the app also announces tag changes over its WebSocket, so clients
don't have to wait for their next poll. notify_push supports messages from
other apps: an app pushes an event to its `notify_custom` channel with a
target user, a message name and an optional JSON body, and notify_push sends
the text `<message> <body>` to that user's connected clients. Custom messages
are not debounced.

- After each request that changed tags, the app sends one message per affected
  user: `file_tags_changed {"revision": <latest revision>}`. A request that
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

OCS endpoints under `/ocs/v2.php/apps/file_tags/api/v1`, all for the current
user:

| Method and path | Purpose |
|---|---|
| `GET /tags` | the visible tags, each with its number of files |
| `GET /tags/{tag}/files?limit=&offset=` | the files with a tag, for the view |
| `GET /files/{fileId}/tags` | the tags of a file and its revision |
| `PATCH /files/{fileId}/tags` | body `{"add": [...], "remove": [...]}`; returns the new tags and revision |
| `POST /files/tags` | body `{"fileIds": [...]}`; the tags of several files at once |
| `GET /changes?since=&limit=` | the change feed |

`PATCH` applies additions and removals atomically on the server. A client
therefore never has to send a full tag list based on a possibly outdated read,
and two clients that change different tags of the same file at the same time
cannot overwrite each other.

Every endpoint first checks that the user can access the file
(`IRootFolder::getUserFolder($user)->getFirstNodeById($fileId)`) and answers
`404` otherwise, so the API never confirms that an inaccessible file exists.

The app also adds a WebDAV property in its own namespace (working name
`{https://github.com/michael-markl/file-tags/ns}tags`) through a Sabre plugin
registered in `appinfo/info.xml`, with preloading for folder listings. The
Files web interface reads tags through it. The app advertises its API version
as a capability, which the daemon checks.

### Visible tags

A tag is visible if at least one file the user can access has it. A user can
lose access to a tagged file, for example when a share is removed, so the
plain list of distinct tags is not enough. `GET /tags` checks for each tag the
user's files with that tag until it finds an accessible one. A background job
removes assignments of files that no longer exist or that the user can no
longer access, which keeps that check short.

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
| `GET /tags/{tag}/files`, list filter, "File tags" view | files with exactly this tag | files with any variant of this tag |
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

Through the public frontend APIs of `@nextcloud/files`, as the system tags
app does for collaborative tags:

| Feature | API |
|---|---|
| tags in folder listings | `registerDavProperty()` |
| filter a listing by tag | `registerFileListFilter()` |
| "File tags" view with all files of a tag | `Navigation.register(new View(...))` |
| show and edit the tags of a file | `registerSidebarTab()` |

## Daemon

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

The daemon cannot use the desktop client's stored credentials. It logs in with
Login Flow v2 (the user confirms in the browser), receives an app password and
stores it in the system keyring: Secret Service on Linux, Keychain on macOS.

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
- the ETag from the sync database when the base was saved;
- the feed revision the account has been synced to.

### Detecting changes

- **Local:** inotify (`IN_ATTRIB`) on Linux and FSEvents (extended attribute
  changes) on macOS, debounced, plus a full scan at startup and periodically
  as a safety net (inotify watches are limited and events can be dropped).
- **Remote:** the change feed, fetched at startup, after reconnecting, and
  then:
  - **with notify_push:** whenever a `file_tags_changed` message arrives with a
    newer revision. The daemon opens its own WebSocket to notify_push (the URL
    is in the server's capabilities) and logs in with its app password. It
    still polls every **15 minutes** as a safety net against missed messages.
  - **without notify_push:** every **60 seconds** by default, configurable
    down to 10 seconds. An empty poll is a single indexed query, so this is
    cheap; for comparison, the desktop client checks the root folder's ETag
    every 30 seconds.

  Each interval gets ±10 % random jitter so that many clients don't poll in
  lockstep. After errors, the daemon backs off exponentially up to 15 minutes.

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
- **Lost-tags guard.** The desktop client replaces a file when it downloads a
  newer version, which drops its extended attributes. If the file's ETag in the
  sync database changed since the base was saved, the local file has no tags
  and the base is not empty, the base is treated as unknown: the tags are
  restored from the server instead of being removed there.
- **Server changes use `PATCH`** with the additions and removals only.
- **Local writes re-read first.** Just before writing, the daemon reads the
  local tags again; if they changed since the decision, it skips the write and
  reconciles again later.
- **The base is updated per tag from the actual final state**, so a partly
  failed run never records an agreement that didn't happen.

### Running

A systemd user service on Linux and a launchd agent on macOS. Logging goes to
the system log (journald, unified logging) with a debug switch.

### Libraries

Candidates, to be checked on crates.io before use: `rusqlite` (SQLite),
`notify` (inotify and FSEvents), `xattr`, `plist`, `reqwest` and `serde_json`
(HTTP and JSON), `keyring` (Secret Service and Keychain), `tokio` (async
runtime), `rust-ini` or similar (desktop client config).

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
   comparison on all supported databases).
2. Server app: Files web interface (property, filter, view, sidebar tab).
3. Daemon: tag encodings and reconciliation, ported with tests.
4. Daemon: config and sync database reader, login, state, local watching,
   change feed; Linux first.
5. Daemon on macOS; packaging (systemd unit, launchd agent, signed binary).

## License

The whole repository is licensed under AGPL-3.0-or-later
([`LICENSES/AGPL-3.0-or-later.txt`](../LICENSES/AGPL-3.0-or-later.txt)).
Code ported from the desktop client is GPL-2.0-or-later there, which allows
relicensing under a later GPL version. Source files carry SPDX headers.

## Open questions

- None at the moment.

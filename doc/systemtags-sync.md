<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Sync support for system tags: design

Status: implemented in `systemtags-sync/` (server app `systemtags_sync`) and in the desktop client.

Nextcloud's system tags (the collaborative tags of the Files app) can be read and changed over
WebDAV, but changing them does not change any ETag. A sync client therefore cannot notice a tag
change without listing every folder. This app adds a second ETag per file and folder that changes
when the system tags of the node or of anything below it change. The desktop client compares it
next to the normal ETag, lists only folders where one of them changed, and reads the tags from that
listing.

No change to Nextcloud itself is needed.

## Goals and non-goals

Goals:

- A system tag change on the server reaches the desktop client without any content change and
  without listing unchanged folders.
- The cost of a change does not depend on the number of users, shares or ACL rules.
- No new access logic: a client sees exactly what core's WebDAV listing shows it.
- Changes of hidden system tags do not make non-admin clients list folders.

Non-goals:

- Storing tags: core does that. The app only observes changes.
- An API to change tags: clients use core's `systemtags` and `systemtags-relations` WebDAV API.
- Tag colors.
- Per-user data such as favorites, shares or personal tags (see [design.md](design.md) for the
  latter).

## Contract for clients

Capability, per requesting user:

```json
"systemtags_sync": { "api-version": 1, "ready": true, "hidden-tags": false }
```

- `ready` turns true after the app has built its copy of the existing tag assignments (see
  [Lifecycle](#lifecycle)). Clients use the properties only while it is true.
- `hidden-tags` is true for admins, who can see and assign hidden tags.

WebDAV properties on every node below `remote.php/dav/files/<user>/`, namespace
`https://github.com/michael-markl/personal-tags-for-nextcloud/ns/systemtags-sync` (prefix `st`):

| Property | Changes when |
| --- | --- |
| `st:systemtags-etag` | a user-visible system tag is assigned to or removed from the node or a node below it, or such a tag is renamed, deleted, or switched between visible and hidden |
| `st:hidden-systemtags-etag` | the same for hidden system tags; served to admins only |

The value of a node whose tags never changed is empty. A folder with mounts below it (received
shares, group folders, external storages) combines its own value with the values of those mounts,
the way core combines normal ETags, so a change inside a received share also changes the
recipient's folders above the mount point.

Moves, new shares and permission changes do not change these values: core's normal ETag already
covers them, and clients compare both.

The tags themselves come from core's `nc:system-tags` property in the same listing.

## Server app

### Data

```
systemtags_sync_etags        fileid (PK) | etag | hidden_etag
systemtags_sync_assignments  fileid | tagid (PK both)
```

- `systemtags_sync_etags` holds the values of nodes that changed. A missing row means empty values.
- `systemtags_sync_assignments` mirrors core's assignments of files. Core deletes a tag's
  assignments before it announces the deletion, so the mirror is the only way to know which files
  lost the tag. It is also the reference for the repair job.

### Recording a change

Listeners:

| Event | Action |
| --- | --- |
| `TagAssignedEvent`, `TagUnassignedEvent` (also fired by the bulk `setObjectIdsForTag`) | Update the mirror; propagate for the files, in the column matching each tag's visibility. |
| `ManagerEvent::EVENT_UPDATE` | If the name changed: propagate for the tag's files (mirror). If the visibility changed: propagate both columns. |
| `ManagerEvent::EVENT_DELETE` | Propagate for the tag's files (mirror), then drop them from the mirror. |

Propagation of a set of file IDs:

1. Look up storage and path of each file in the file cache.
2. Collect the paths of the file and all its ancestors in that storage. In the group folders'
   shared storage, stop at the folder's own root (`__groupfolders/<id>`) and skip versions and
   trash, like core's propagator; otherwise every change in any group folder would update the same
   rows.
3. Resolve the paths to file IDs (storage plus path hash), insert missing rows, and set one fresh
   `uniqid()` in the affected column of all of them.

Shares need no special handling: a share is a view into the owner's storage, so the shared folder is
one of the ancestors. Moves between storages keep the file ID.

### Serving the values

A Sabre plugin answers the two properties. For a listing it loads the values of the folder and its
children with one query. For a folder with mounts below it (from the request user's mount manager)
it returns `md5(own value :: relative mount path/mount root value :: …)`, sorted by path, and the
plain value otherwise. The hidden property is only answered for admins.

### Background job and commands

- `Repair` (daily) compares the mirror with core's assignments, tag by tag and in pages. Every
  difference is propagated and corrected in the mirror. This catches events lost in crashes,
  changes while the app was disabled, and direct database edits. Its first complete run after
  installation fills the mirror and sets `ready`. It also removes rows of files that no longer
  exist.
- `occ systemtags_sync:repair` runs the same at once, for example right after installing or
  re-enabling the app.
- `occ systemtags_sync:status` shows readiness, mirror size and the last repair run.

### Lifecycle

| Situation | Behaviour |
| --- | --- |
| Install | Tables are created. `ready` is false until the first repair run. |
| Disabled | Nothing is recorded; the capability is gone, so clients do not rely on the properties. |
| Re-enabled | Changes made meanwhile are unknown until the next repair run, or at once with `occ systemtags_sync:repair`. |
| Uninstall | Tables are dropped; clients fall back to not synchronizing system tags. |

## Desktop client

### Local representation

| Local tag | Server side |
| --- | --- |
| `Work` | personal tag `Work` (personal tags app) |
| `shared:Work` | visible system tag `Work` |
| `hidden:Work` | hidden system tag `Work` (admins, opt-in) |

- Prefixes are recognized ignoring case and written in lowercase.
- System tag names compare ignoring case, like the server's own uniqueness rule. The local spelling
  follows the server's.
- The personal tags app rejects personal tags starting with `shared:` or `hidden:`. Older ones are
  left untouched by the client.

### Settings

Per account, in the "Tags" panel:

- "Synchronize personal tags", shown if the server has the personal tags app.
- "Synchronize shared tags (shared:)", shown if `systemtags_sync` is ready. On by default.
- "Enable sync for hidden tags (admins only)", shown only if the capability says `hidden-tags`, and
  only with shared tags on. Off by default. A note warns that hidden tags can control retention and
  access rules.

### Change detection

- Listings request `nc:system-tags`, `st:systemtags-etag` and, with hidden tags on,
  `st:hidden-systemtags-etag`.
- The journal stores the two values per folder, written only after the folder's files were
  reconciled without errors. A folder is listed again if its normal ETag, permissions or one of the
  stored values differ from the server's. A missing stored value counts as different, so turning
  the feature on lists every folder once.
- The values of the sync folder's root are kept in the journal's key-value store and compared by
  the periodic ETag check, so a tag change alone starts a sync.

### Reconciling

A file is a candidate when, in an enabled namespace, its local tags differ from its tag base, or the
listed server tags differ from the base. Files in folders that were not listed but have changed
local tags get their server tags with a PROPFIND of the file.

Each namespace is reconciled with the existing three-way merge, and the other namespaces' local tags
are carried through untouched. The tag base keeps one list in local form, for example
`Work, shared:Project`, and each namespace updates only its part. The same safety rules apply in
every namespace: with an unknown base nothing is removed, tags missing after a content transfer are
restored, and unreadable local tags never cause a server change.

### Writing system tags

| Case | Behaviour |
| --- | --- |
| Assign an existing tag | `PUT systemtags-relations/files/<fileid>/<tagid>` |
| Remove a tag | `DELETE systemtags-relations/files/<fileid>/<tagid>` |
| Local `shared:New` for a tag that does not exist | Create and assign it with one `POST systemtags-relations/files/<fileid>` (visible, assignable) |
| Local `hidden:New` for a hidden tag that does not exist | Not created; stays local and is counted in the status |
| Tag the user may not assign (`can-assign` false) | Read-only: a local removal comes back on the next run; a local addition is not sent, stays local and is counted in the status |
| Server rejects a change, for example on a file without write permission | Local tags stay as they are, the base keeps the old state, the change is retried next run and counted in the status |
| Name longer than 64 bytes | Never sent; stays local |
| Server tag the platform cannot store locally (on Linux: commas, leading or trailing spaces) | Never written locally, never removed because it is missing locally |

### Status

The status line of the "Tags" panel adds the number of tags that could not be shared.

## Tests

- Server app: propagation in home folders, shares and group folder paths; mount combination for a
  share recipient; visible versus hidden; tag rename, deletion and visibility change; repair after a
  direct database change; capability per user; the WebDAV properties.
- Client: namespace split and recombination; prefix and case handling; listing parser for
  `nc:system-tags`; whole sync runs against a fake server with system tags, including a tag change
  without content change in a subfolder, writes, creation, permission errors and hidden tags.
- End to end (`e2e/test_desktop_client.py`): a system tag assigned on the server without content
  change appears locally as `shared:Name`; local `shared:` additions, removals and new tags reach
  the server; a server-side rename becomes a local rename; an admin with hidden tags enabled gets
  and changes `hidden:` tags, and a non-admin sees none.

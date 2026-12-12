<!--
  - SPDX-FileCopyrightText: 2026 Personal tags contributors
  - SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Sync support for system tags

Nextcloud app (`systemtags_sync`) that adds a system tag ETag to every file and folder, so sync
clients notice changes of system tags without listing every folder. See
[../doc/systemtags-sync.md](../doc/systemtags-sync.md) for the design.

## Install

Copy or link this folder to the server's `apps/systemtags_sync`, then:

```bash
php occ app:enable systemtags_sync
php occ systemtags_sync:repair
```

The repair run records the existing tag assignments; until it has run once, clients do not use the
app. A daily background job repeats it to catch changes the app could not see.

## Develop

Tests run against a Nextcloud server checkout with the app linked into its `apps` folder:

```bash
NEXTCLOUD_ROOT=/path/to/server "$NEXTCLOUD_ROOT/vendor-bin/phpunit/vendor/bin/phpunit" -c phpunit.xml
```

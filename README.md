# Personal tags for Nextcloud

Personal file tags for Nextcloud, synchronized with Finder tags on macOS and
`user.xdg.tags` on Linux.

- [`server-app/`](server-app/README.md): Nextcloud app (33 and newer) that stores
  the tags and adds them to the Files web interface: filter, "Personal tags" view,
  sidebar tab and settings (PHP, TypeScript).
- [`systemtags-sync/`](systemtags-sync/README.md): Nextcloud app (`systemtags_sync`) that lets
  sync clients notice changes of system tags (the collaborative tags of the Files app) without
  listing every folder. The desktop client shows system tags locally as `shared:Name`. See
  [doc/systemtags-sync.md](doc/systemtags-sync.md).
- [`desktop-client/`](https://github.com/michael-markl/nc-desktop/tree/claude/fervent-dijkstra-hoibhx)
  (git submodule): the Nextcloud desktop client with personal tag synchronization
  built into its sync engine, for Linux and macOS (C++, Qt). Its
  [`doc/personal-tags.md`](https://github.com/michael-markl/nc-desktop/blob/claude/fervent-dijkstra-hoibhx/doc/personal-tags.md)
  describes the client side. Clone with `git clone --recurse-submodules`, or run
  `git submodule update --init` in an existing clone.

See [doc/design.md](doc/design.md) for the design.

## End-to-end test

[`e2e/run.sh`](e2e/run.sh) builds `nextcloudcmd` from the `desktop-client`
submodule, starts Nextcloud 33 with the app in a container, and runs
[`e2e/test_desktop_client.py`](e2e/test_desktop_client.py): tags changed locally
and on the server, merged, kept across downloads, and picked up by a second
client, plus system tags as `shared:` tags and hidden tags for an admin. It needs Docker (or `CONTAINER=podman`) and python3 on Linux, and runs
in CI as the "Desktop client end-to-end test" job.

## License

AGPL-3.0-or-later, see [LICENSES/AGPL-3.0-or-later.txt](LICENSES/AGPL-3.0-or-later.txt).
The `desktop-client` submodule keeps the desktop client's license, GPL-2.0-or-later.

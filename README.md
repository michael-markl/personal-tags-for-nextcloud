# Personal tags for Nextcloud

Personal file tags for Nextcloud, synchronized with Finder tags on macOS and
`user.xdg.tags` on Linux.

- [`server-app/`](server-app/README.md): Nextcloud app (33 and newer) that stores
  the tags and adds them to the Files web interface: filter, "Personal tags" view,
  sidebar tab and settings (PHP, TypeScript).
- [`daemon/`](daemon/README.md): sync daemon for Linux and macOS that runs next to
  the Nextcloud desktop client and keeps the tags of synced files in step with
  the server (Rust).

See [doc/design.md](doc/design.md) for the design.

## License

AGPL-3.0-or-later, see [LICENSES/AGPL-3.0-or-later.txt](LICENSES/AGPL-3.0-or-later.txt).

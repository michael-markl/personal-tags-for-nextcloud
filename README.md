# File tags

Personal file tags for Nextcloud, synchronized with Finder tags on macOS and
`user.xdg.tags` on Linux.

- `server-app/`: Nextcloud server app that stores the tags and adds them to the
  Files web interface (PHP, TypeScript). *Not started yet.*
- `daemon/`: sync daemon that runs next to the Nextcloud desktop client and keeps
  the tags of synced files in step with the server (Rust). *Not started yet.*

See [doc/design.md](doc/design.md) for the design.

## License

AGPL-3.0-or-later, see [LICENSES/AGPL-3.0-or-later.txt](LICENSES/AGPL-3.0-or-later.txt).

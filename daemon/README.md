# personal-tags daemon

> **Superseded.** Tag synchronization is now part of the desktop client (see the
> `desktop-client/` submodule). This daemon is no longer developed.

Keeps the tags of files synced by the Nextcloud desktop client in step with the personal tags app:
Finder tags on macOS, `user.xdg.tags` on Linux (Dolphin and other file managers). See
[../doc/design.md](../doc/design.md).

## Build

```bash
cargo build --release
```

The binary is `target/release/personal-tags`. To pack it with the service files into
`target/dist/personal-tags-<version>-<target>.tar.gz`:

```bash
sh packaging/package.sh target/release/personal-tags x86_64-unknown-linux-gnu
```

## Install

From a release archive or a build, install the binary to `~/.local/bin` and start it with the
session (systemd user service on Linux, launchd agent on macOS):

```bash
sh packaging/install.sh
```

## Use

The server needs the personal tags app. The daemon reads the desktop client's configuration to find
accounts and sync folders; folders with virtual files are not supported yet.

Allow the daemon to access your accounts. It opens Login Flow v2: confirm in the browser, and the
daemon stores an app password in the system keyring.

```bash
personal-tags login
```

Check what can be synced, then run:

```bash
personal-tags status
```

```bash
personal-tags run
```

`personal-tags run --once` syncs once and exits. On systems without a keyring, `--credentials-file
PATH` keeps the app passwords in a file that must be readable by its owner only.

Logging is controlled with `PERSONAL_TAGS_LOG`, for example `PERSONAL_TAGS_LOG=debug`.

## Tests

```bash
cargo test
```

Tests that use extended attributes are skipped where the temporary directory's file system does
not support them.

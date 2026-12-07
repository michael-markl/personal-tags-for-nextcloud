# file-tags daemon

Keeps the tags of files synced by the Nextcloud desktop client in step with the file tags app:
Finder tags on macOS, `user.xdg.tags` on Linux (Dolphin and other file managers). See
[../doc/design.md](../doc/design.md).

## Build

```bash
cargo build --release
```

The binary is `target/release/file-tags`.

## Use

The server needs the file tags app. The daemon reads the desktop client's configuration to find
accounts and sync folders; folders with virtual files are not supported yet.

Allow the daemon to access your accounts. It opens Login Flow v2: confirm in the browser, and the
daemon stores an app password in the system keyring.

```bash
file-tags login
```

Check what can be synced, then run:

```bash
file-tags status
```

```bash
file-tags run
```

`file-tags run --once` syncs once and exits. On systems without a keyring, `--credentials-file
PATH` keeps the app passwords in a file that must be readable by its owner only.

Logging is controlled with `FILE_TAGS_LOG`, for example `FILE_TAGS_LOG=debug`.

## Tests

```bash
cargo test
```

Tests that use extended attributes are skipped where the temporary directory's file system does
not support them.

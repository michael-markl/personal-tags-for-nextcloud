#!/bin/sh
# SPDX-FileCopyrightText: 2026 Personal tags contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Installs the personal-tags binary for the current user and starts it at login.
#
#   install.sh [path/to/personal-tags]
#
# Without an argument, the binary from the release archive (next to the packaging directory) or
# the release build is used. Run `personal-tags login` before or after installing; the service
# retries until credentials exist.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
if [ -n "${1:-}" ]; then
	source_binary=$1
elif [ -x "$here/../personal-tags" ]; then
	source_binary="$here/../personal-tags"
else
	source_binary="$here/../target/release/personal-tags"
fi
if [ ! -x "$source_binary" ]; then
	echo "No binary at $source_binary; build it with 'cargo build --release' first." >&2
	exit 1
fi

bin_dir="$HOME/.local/bin"
mkdir -p "$bin_dir"
cp "$source_binary" "$bin_dir/personal-tags"
binary="$bin_dir/personal-tags"
echo "Installed $binary"

case "$(uname -s)" in
Darwin)
	agents="$HOME/Library/LaunchAgents"
	plist="$agents/com.github.michael-markl.personal-tags.plist"
	log="$HOME/Library/Logs/personal-tags.log"
	mkdir -p "$agents" "$(dirname "$log")"
	sed -e "s|@BINARY@|$binary|" -e "s|@LOG@|$log|" "$here/macos/com.github.michael-markl.personal-tags.plist" > "$plist"
	echo "Installed $plist"
	if command -v launchctl >/dev/null 2>&1; then
		launchctl bootout "gui/$(id -u)" "$plist" 2>/dev/null || true
		launchctl bootstrap "gui/$(id -u)" "$plist"
		echo "Started; the log is $log"
	fi
	;;
*)
	units="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
	unit="$units/personal-tags.service"
	mkdir -p "$units"
	sed -e "s|@BINARY@|$binary|" "$here/linux/personal-tags.service" > "$unit"
	echo "Installed $unit"
	if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
		systemctl --user daemon-reload
		systemctl --user enable --now personal-tags.service
		echo "Started; see 'journalctl --user -u personal-tags'"
	else
		echo "No systemd user session; start it with 'systemctl --user enable --now personal-tags' in your session."
	fi
	;;
esac

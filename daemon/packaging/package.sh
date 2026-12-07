#!/bin/sh
# SPDX-FileCopyrightText: 2026 Personal tags contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Packs a daemon binary with its service files into
# target/dist/personal-tags-<version>-<target>.tar.gz.
#
#   package.sh path/to/personal-tags <target name>
set -eu

binary=$1
target_name=$2
daemon=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$daemon/Cargo.toml" | head -n 1)
name="personal-tags-$version-$target_name"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name"
cp "$binary" "$stage/$name/personal-tags"
chmod 755 "$stage/$name/personal-tags"
cp -R "$daemon/packaging" "$stage/$name/packaging"
rm -f "$stage/$name/packaging/package.sh"
cp "$daemon/README.md" "$stage/$name/"
cp "$daemon/../LICENSES/AGPL-3.0-or-later.txt" "$stage/$name/LICENSE"

mkdir -p "$daemon/target/dist"
archive="$daemon/target/dist/$name.tar.gz"
tar -czf "$archive" -C "$stage" "$name"
echo "$archive"

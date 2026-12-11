#!/bin/sh
# SPDX-FileCopyrightText: 2026 Personal tags contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Packs the app into build/systemtags_sync-<version>.tar.gz, ready to extract into a server's apps
# directory.
set -eu

app=$(cd "$(dirname "$0")/.." && pwd)
cd "$app"
version=$(sed -n 's:.*<version>\(.*\)</version>.*:\1:p' appinfo/info.xml | head -n 1)

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
target="$stage/systemtags_sync"
mkdir -p "$target"
cp -R appinfo lib img README.md "$target/"
cp ../LICENSES/AGPL-3.0-or-later.txt "$target/LICENSE"

mkdir -p build
archive="build/systemtags_sync-$version.tar.gz"
tar -czf "$archive" -C "$stage" systemtags_sync
echo "$app/$archive"

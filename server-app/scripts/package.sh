#!/bin/sh
# SPDX-FileCopyrightText: 2026 Personal tags contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Packs the built app into build/personal_tags-<version>.tar.gz, ready to extract into a server's
# apps directory. Run `npm ci && npm run build` first.
set -eu

app=$(cd "$(dirname "$0")/.." && pwd)
cd "$app"
version=$(sed -n 's:.*<version>\(.*\)</version>.*:\1:p' appinfo/info.xml | head -n 1)
for built in js/personal_tags-init.mjs js/personal_tags-admin.mjs js/personal_tags-personal.mjs css/personal_tags-init.css; do
	if [ ! -f "$built" ]; then
		echo "Missing $built; run 'npm ci && npm run build' first." >&2
		exit 1
	fi
done

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
target="$stage/personal_tags"
mkdir -p "$target"
cp -R appinfo lib templates img js css README.md "$target/"
cp ../LICENSES/AGPL-3.0-or-later.txt "$target/LICENSE"
# Source maps are large and only useful for development.
find "$target/js" -name '*.map' -delete

mkdir -p build
archive="build/personal_tags-$version.tar.gz"
tar -czf "$archive" -C "$stage" personal_tags
echo "$app/$archive"

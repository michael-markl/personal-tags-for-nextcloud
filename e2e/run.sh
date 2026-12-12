#!/bin/bash
# SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Builds nextcloudcmd from the desktop-client submodule, starts a Nextcloud server with the
# personal tags app in a container, and runs test_desktop_client.py against it. Needs Docker
# (or Podman with CONTAINER=podman) and python3 on a Linux host.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLIENT="$ROOT/desktop-client"
CONTAINER=${CONTAINER:-docker}
CLIENT_IMAGE=${CLIENT_IMAGE:-ghcr.io/nextcloud/continuous-integration-client-qt6:client-sid-6.10.2-4}
SERVER_IMAGE=${SERVER_IMAGE:-nextcloud:33-apache}
SERVER_NAME=${SERVER_NAME:-personal-tags-e2e}
PORT=${PORT:-8080}
WORKDIR=${E2E_WORKDIR:-$(mktemp -d)}
BUILD_DIR="$CLIENT/build-e2e"
NC_USER=alice
NC_PASSWORD=e2e-Secret-Passw0rd
NC_ADMIN_USER=bob
NC_ADMIN_PASSWORD=e2e-Admin-Secret-Passw0rd

if [ ! -f "$CLIENT/CMakeLists.txt" ]; then
    echo "desktop-client is missing; run: git submodule update --init" >&2
    exit 1
fi

if [ ! -x "$BUILD_DIR/bin/nextcloudcmd" ]; then
    echo "::group::Build nextcloudcmd"
    "$CONTAINER" run --rm -v "$CLIENT:$CLIENT" -w "$CLIENT" "$CLIENT_IMAGE" bash -c "
        set -e
        cmake -S . -B '$BUILD_DIR' -G Ninja -DCMAKE_BUILD_TYPE=Debug -DQT_MAJOR_VERSION=6 \
            -DBUILD_TESTING=OFF -DBUILD_UPDATER=OFF -DBUILD_SHELL_INTEGRATION=OFF
        ninja -C '$BUILD_DIR' nextcloudcmd
        chown -R $(id -u):$(id -g) '$BUILD_DIR'"
    echo "::endgroup::"
fi

cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo "::group::Server log"
        "$CONTAINER" exec "$SERVER_NAME" sh -c 'cat /var/www/html/data/nextcloud.log 2>/dev/null | tail -n 200' || true
        echo "::endgroup::"
    fi
    "$CONTAINER" rm -f "$SERVER_NAME" >/dev/null 2>&1 || true
    exit "$status"
}
trap cleanup EXIT

echo "::group::Start Nextcloud"
"$CONTAINER" rm -f "$SERVER_NAME" >/dev/null 2>&1 || true
"$CONTAINER" run -d --name "$SERVER_NAME" -p "$PORT:80" \
    -e SQLITE_DATABASE=nextcloud \
    -e NEXTCLOUD_ADMIN_USER=admin \
    -e NEXTCLOUD_ADMIN_PASSWORD=e2e-Admin-Passw0rd \
    -e NEXTCLOUD_TRUSTED_DOMAINS=localhost \
    -v "$ROOT/server-app:/var/www/html/custom_apps/personal_tags:ro" \
    -v "$ROOT/systemtags-sync:/var/www/html/custom_apps/systemtags_sync:ro" \
    "$SERVER_IMAGE" >/dev/null
for _ in $(seq 1 120); do
    if curl -fsS "http://localhost:$PORT/status.php" 2>/dev/null | grep -q '"installed":true'; then
        break
    fi
    sleep 5
done
occ() { "$CONTAINER" exec -u www-data "$SERVER_NAME" php occ "$@"; }
occ status
occ app:enable personal_tags
occ app:enable systemtags_sync
occ config:system:set skeletondirectory --value=''
"$CONTAINER" exec -u www-data -e OC_PASS="$NC_PASSWORD" "$SERVER_NAME" php occ user:add --password-from-env "$NC_USER"
"$CONTAINER" exec -u www-data -e OC_PASS="$NC_ADMIN_PASSWORD" "$SERVER_NAME" php occ user:add --password-from-env --group admin "$NC_ADMIN_USER"
# Records the existing system tag assignments, after which clients may rely on the app.
occ systemtags_sync:repair
# Web workers cache the enabled apps in APCu, so they may not know about the app yet.
"$CONTAINER" restart "$SERVER_NAME" >/dev/null
capabilities_ready=false
for _ in $(seq 1 60); do
    if curl -fsS -u "$NC_USER:$NC_PASSWORD" -H "OCS-APIRequest: true" \
        "http://localhost:$PORT/ocs/v1.php/cloud/capabilities?format=json" 2>/dev/null \
        | grep '"personal_tags"' | grep -q '"systemtags_sync":{"api-version":1,"ready":true'; then
        capabilities_ready=true
        break
    fi
    sleep 2
done
if [ "$capabilities_ready" != true ]; then
    echo "The server does not announce the personal tags app and a ready system tags sync app" >&2
    exit 1
fi
echo "::endgroup::"

mkdir -p "$WORKDIR"
export NC_URL="http://localhost:$PORT" NC_USER NC_PASSWORD NC_ADMIN_USER NC_ADMIN_PASSWORD E2E_WORKDIR="$WORKDIR"
export NEXTCLOUDCMD="$CONTAINER run --rm --network host --user $(id -u):$(id -g) -e HOME=/tmp -v $CLIENT:$CLIENT:ro -v $WORKDIR:$WORKDIR $CLIENT_IMAGE $BUILD_DIR/bin/nextcloudcmd"
python3 "$ROOT/e2e/test_desktop_client.py"

#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Nextcloud GmbH and Nextcloud contributors
# SPDX-License-Identifier: AGPL-3.0-or-later
"""End-to-end test of personal tag synchronization between nextcloudcmd and a real server.

Runs nextcloudcmd (with --personal-tags) against a Nextcloud server that has the personal tags
app enabled, changes tags on both sides, and checks the result through the app's OCS API and
the user.xdg.tags extended attribute. Linux only.

Environment:
  NC_URL        server URL, e.g. http://localhost:8080
  NC_USER       user to sync as
  NC_PASSWORD   the user's password
  NEXTCLOUDCMD  command that runs nextcloudcmd, split on spaces (e.g. a `docker run ...` prefix)
  E2E_WORKDIR   directory for the local sync folders
"""

import base64
import json
import os
import shlex
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

NC_URL = os.environ["NC_URL"].rstrip("/")
NC_USER = os.environ["NC_USER"]
NC_PASSWORD = os.environ["NC_PASSWORD"]
NEXTCLOUDCMD = shlex.split(os.environ["NEXTCLOUDCMD"])
WORKDIR = os.environ["E2E_WORKDIR"]

TAG_ATTRIBUTE = "user.xdg.tags"
API = "/ocs/v2.php/apps/personal_tags/api/v1/"
AUTH = "Basic " + base64.b64encode(f"{NC_USER}:{NC_PASSWORD}".encode()).decode()


class Failure(Exception):
    pass


def request(method, path, body=None, headers=None):
    data = body if isinstance(body, (bytes, type(None))) else json.dumps(body).encode()
    req = urllib.request.Request(NC_URL + path, data=data, method=method)
    req.add_header("Authorization", AUTH)
    for key, value in (headers or {}).items():
        req.add_header(key, value)
    try:
        with urllib.request.urlopen(req) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()


def ocs(method, endpoint, body=None):
    headers = {"OCS-APIRequest": "true", "Accept": "application/json"}
    if body is not None:
        headers["Content-Type"] = "application/json"
    separator = "&" if "?" in endpoint else "?"
    status, content = request(method, API + endpoint + separator + "format=json", body, headers)
    if status >= 300:
        raise Failure(f"{method} {endpoint} answered {status}: {content[:500]!r}")
    return json.loads(content)["ocs"]["data"]


def dav_path(path):
    return f"/remote.php/dav/files/{urllib.parse.quote(NC_USER)}/" + urllib.parse.quote(path)


def put(path, content):
    status, body = request("PUT", dav_path(path), content)
    if status not in (201, 204):
        raise Failure(f"PUT {path} answered {status}: {body[:200]!r}")


def file_id(path):
    body = b'<d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:prop><oc:fileid/></d:prop></d:propfind>'
    status, content = request("PROPFIND", dav_path(path), body, {"Depth": "0", "Content-Type": "application/xml"})
    if status != 207:
        raise Failure(f"PROPFIND {path} answered {status}")
    element = ET.fromstring(content).find(".//{http://owncloud.org/ns}fileid")
    return int(element.text)


def server_tags(path):
    files = ocs("POST", "files/tags", {"fileIds": [file_id(path)]})["files"]
    return sorted(files[0]["tags"]) if files else None


def change_server_tags(path, add=(), remove=()):
    ocs("PATCH", f"files/{file_id(path)}/tags", {"add": list(add), "remove": list(remove)})


def server_revision():
    """The revision of the latest change in the feed."""
    revision = 0
    while True:
        page = ocs("GET", f"changes?since={revision}&limit=500")
        revision = page["revision"]
        if not page["hasMore"]:
            return revision


def local_tags(folder, path):
    try:
        raw = os.getxattr(os.path.join(folder, path), TAG_ATTRIBUTE)
    except OSError:
        return []
    return sorted(tag.strip() for tag in raw.decode().split(",") if tag.strip())


def set_local_tags(folder, path, tags):
    os.setxattr(os.path.join(folder, path), TAG_ATTRIBUTE, ",".join(tags).encode())


def sync(folder):
    os.makedirs(folder, exist_ok=True)
    command = NEXTCLOUDCMD + ["--non-interactive", "--personal-tags", "-u", NC_USER, "-p", NC_PASSWORD, folder, NC_URL]
    result = subprocess.run(command, capture_output=True, text=True)
    log = result.stdout + result.stderr
    if result.returncode != 0:
        print(log[-20000:])
        raise Failure(f"nextcloudcmd failed with exit code {result.returncode}")
    if "Personal tags are not synchronized" in log:
        print(log[-20000:])
        raise Failure("nextcloudcmd did not enable personal tag synchronization")
    return log


def expect(actual, expected, what):
    if actual != expected:
        raise Failure(f"{what}: expected {expected!r}, got {actual!r}")
    print(f"  ok: {what} == {expected!r}")


def main():
    first = os.path.join(WORKDIR, "first")
    second = os.path.join(WORKDIR, "second")

    print("Initial content")
    request("MKCOL", dav_path("docs"))
    put("docs/report.txt", b"report")
    put("plain.txt", b"plain")
    sync(first)
    expect(local_tags(first, "docs/report.txt"), [], "report has no local tags yet")

    print("Local tags reach the server")
    set_local_tags(first, "docs/report.txt", ["red", "project"])
    set_local_tags(first, "docs", ["folder"])
    sync(first)
    expect(server_tags("docs/report.txt"), ["project", "red"], "server tags of report")
    expect(server_tags("docs"), ["folder"], "server tags of docs")

    print("Server tags reach the client without a content change")
    change_server_tags("plain.txt", add=["blue", "Grün"])
    change_server_tags("docs/report.txt", add=["blue"])
    sync(first)
    expect(local_tags(first, "plain.txt"), ["Grün", "blue"], "local tags of plain")
    expect(local_tags(first, "docs/report.txt"), ["blue", "project", "red"], "local tags of report")

    print("Removals propagate both ways")
    set_local_tags(first, "docs/report.txt", ["blue", "project"])
    change_server_tags("plain.txt", remove=["blue"])
    sync(first)
    expect(server_tags("docs/report.txt"), ["blue", "project"], "server tags of report after a local removal")
    expect(local_tags(first, "plain.txt"), ["Grün"], "local tags of plain after a server removal")

    print("Concurrent changes are merged")
    set_local_tags(first, "docs/report.txt", ["blue", "project", "local"])
    change_server_tags("docs/report.txt", add=["remote"], remove=["blue"])
    sync(first)
    expect(server_tags("docs/report.txt"), ["local", "project", "remote"], "server tags after concurrent changes")
    expect(local_tags(first, "docs/report.txt"), ["local", "project", "remote"], "local tags after concurrent changes")

    print("A download keeps the local tags")
    put("docs/report.txt", b"report, second version")
    sync(first)
    with open(os.path.join(first, "docs/report.txt"), "rb") as file:
        expect(file.read(), b"report, second version", "downloaded content")
    expect(local_tags(first, "docs/report.txt"), ["local", "project", "remote"], "local tags after a download")
    expect(server_tags("docs/report.txt"), ["local", "project", "remote"], "server tags after a download")

    print("The server rejects tags with commas")
    status, _ = request("PATCH", API + f"files/{file_id('plain.txt')}/tags?format=json", {"add": ["one,two"], "remove": []},
                        {"OCS-APIRequest": "true", "Content-Type": "application/json"})
    expect(status, 400, "status of adding a tag with a comma")
    expect(server_tags("plain.txt"), ["Grün"], "server tags after the rejected comma tag")

    print("A tag the local side cannot store stays on the server")
    change_server_tags("plain.txt", add=[" padded "])
    sync(first)
    expect(local_tags(first, "plain.txt"), ["Grün"], "local tags of plain without the padded tag")
    set_local_tags(first, "plain.txt", ["Grün", "added"])
    sync(first)
    expect(server_tags("plain.txt"), [" padded ", "Grün", "added"], "server tags keep the padded tag")

    print("A new local file is uploaded with its tags")
    with open(os.path.join(first, "new.txt"), "wb") as file:
        file.write(b"new")
    set_local_tags(first, "new.txt", ["fresh"])
    sync(first)
    expect(server_tags("new.txt"), ["fresh"], "server tags of a new file")

    print("A run without changes changes nothing")
    revision = server_revision()
    sync(first)
    expect(server_revision(), revision, "server revision after an idle run")

    print("A second client gets every tag")
    sync(second)
    expect(local_tags(second, "docs/report.txt"), ["local", "project", "remote"], "second client: report")
    expect(local_tags(second, "docs"), ["folder"], "second client: docs")
    expect(local_tags(second, "plain.txt"), ["Grün", "added"], "second client: plain")
    expect(local_tags(second, "new.txt"), ["fresh"], "second client: new")
    expect(server_revision(), revision, "server revision after the second client's first run")

    print("A change on one client reaches the other")
    set_local_tags(second, "new.txt", [])
    sync(second)
    sync(first)
    expect(server_tags("new.txt"), [], "server tags after removing all tags on the second client")
    expect(local_tags(first, "new.txt"), [], "first client after removing all tags on the second client")

    print("All end-to-end checks passed")


if __name__ == "__main__":
    try:
        main()
    except Failure as failure:
        print(f"FAILED: {failure}", file=sys.stderr)
        sys.exit(1)

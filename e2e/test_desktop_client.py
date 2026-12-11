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
  NC_ADMIN_USER, NC_ADMIN_PASSWORD
                an admin, who creates system tags and synchronizes hidden ones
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
NC_ADMIN_USER = os.environ["NC_ADMIN_USER"]
NC_ADMIN_PASSWORD = os.environ["NC_ADMIN_PASSWORD"]
NEXTCLOUDCMD = shlex.split(os.environ["NEXTCLOUDCMD"])
WORKDIR = os.environ["E2E_WORKDIR"]

TAG_ATTRIBUTE = "user.xdg.tags"
API = "/ocs/v2.php/apps/personal_tags/api/v1/"
USER = (NC_USER, NC_PASSWORD)
ADMIN = (NC_ADMIN_USER, NC_ADMIN_PASSWORD)
OC = "{http://owncloud.org/ns}"
NC = "{http://nextcloud.org/ns}"


class Failure(Exception):
    pass


def request(method, path, body=None, headers=None, user=USER, with_headers=False):
    data = body if isinstance(body, (bytes, type(None))) else json.dumps(body).encode()
    req = urllib.request.Request(NC_URL + path, data=data, method=method)
    req.add_header("Authorization", "Basic " + base64.b64encode(f"{user[0]}:{user[1]}".encode()).decode())
    for key, value in (headers or {}).items():
        req.add_header(key, value)
    try:
        with urllib.request.urlopen(req) as response:
            result = (response.status, response.read(), response.headers)
    except urllib.error.HTTPError as error:
        result = (error.code, error.read(), error.headers)
    return result if with_headers else result[:2]


def ocs(method, endpoint, body=None):
    headers = {"OCS-APIRequest": "true", "Accept": "application/json"}
    if body is not None:
        headers["Content-Type"] = "application/json"
    separator = "&" if "?" in endpoint else "?"
    status, content = request(method, API + endpoint + separator + "format=json", body, headers)
    if status >= 300:
        raise Failure(f"{method} {endpoint} answered {status}: {content[:500]!r}")
    return json.loads(content)["ocs"]["data"]


def dav_path(path, user=USER):
    return f"/remote.php/dav/files/{urllib.parse.quote(user[0])}/" + urllib.parse.quote(path)


def put(path, content, user=USER):
    status, body = request("PUT", dav_path(path, user), content, user=user)
    if status not in (201, 204):
        raise Failure(f"PUT {path} answered {status}: {body[:200]!r}")


def file_id(path, user=USER):
    body = b'<d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:prop><oc:fileid/></d:prop></d:propfind>'
    status, content = request("PROPFIND", dav_path(path, user), body, {"Depth": "0", "Content-Type": "application/xml"}, user=user)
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


def create_system_tag(name, visible=True):
    """Creates a system tag as the admin and returns its ID."""
    status, body, headers = request("POST", "/remote.php/dav/systemtags/", {"name": name, "userVisible": visible, "userAssignable": True},
                                    {"Content-Type": "application/json"}, user=ADMIN, with_headers=True)
    if status != 201:
        raise Failure(f"creating system tag {name} answered {status}: {body[:200]!r}")
    return headers["Content-Location"].rstrip("/").rsplit("/", 1)[-1]


def assign_system_tag(path, tag_id, user=USER):
    status, body = request("PUT", f"/remote.php/dav/systemtags-relations/files/{file_id(path, user)}/{tag_id}", b"", user=user)
    if status not in (201, 409):
        raise Failure(f"assigning system tag {tag_id} to {path} answered {status}: {body[:200]!r}")


def rename_system_tag(tag_id, name):
    body = ('<d:propertyupdate xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:set><d:prop>'
            f'<oc:display-name>{name}</oc:display-name></d:prop></d:set></d:propertyupdate>').encode()
    status, content = request("PROPPATCH", f"/remote.php/dav/systemtags/{tag_id}", body, {"Content-Type": "application/xml"}, user=ADMIN)
    if status != 207:
        raise Failure(f"renaming system tag {tag_id} answered {status}: {content[:200]!r}")


def system_tags(path, user=USER, visible=True):
    """The names of the file's system tags that the user sees, visible or hidden ones."""
    body = b'<d:propfind xmlns:d="DAV:" xmlns:nc="http://nextcloud.org/ns"><d:prop><nc:system-tags/></d:prop></d:propfind>'
    status, content = request("PROPFIND", dav_path(path, user), body, {"Depth": "0", "Content-Type": "application/xml"}, user=user)
    if status != 207:
        raise Failure(f"PROPFIND {path} answered {status}")
    tags = ET.fromstring(content).iter(NC + "system-tag")
    return sorted(tag.text for tag in tags if (tag.get(OC + "user-visible") != "false") == visible)


def local_tags(folder, path, prefix=None):
    try:
        raw = os.getxattr(os.path.join(folder, path), TAG_ATTRIBUTE)
    except OSError:
        return []
    tags = sorted(tag.strip() for tag in raw.decode().split(",") if tag.strip())
    if prefix is None:
        return tags
    return [tag for tag in tags if tag.startswith(prefix)]


def set_local_tags(folder, path, tags):
    os.setxattr(os.path.join(folder, path), TAG_ATTRIBUTE, ",".join(tags).encode())


def sync(folder, flags=("--personal-tags",), user=USER):
    os.makedirs(folder, exist_ok=True)
    command = NEXTCLOUDCMD + ["--non-interactive", *flags, "-u", user[0], "-p", user[1], folder, NC_URL]
    result = subprocess.run(command, capture_output=True, text=True)
    log = result.stdout + result.stderr
    if result.returncode != 0:
        print(log[-20000:])
        raise Failure(f"nextcloudcmd failed with exit code {result.returncode}")
    for flag, warning in (("--personal-tags", "Personal tags are not synchronized"), ("--shared-tags", "Shared tags are not synchronized")):
        if flag in flags and warning in log:
            print(log[-20000:])
            raise Failure(f"nextcloudcmd did not enable {flag}")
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

    print("The server rejects tags Linux file managers cannot store")
    for tag, what in (("one,two", "a comma"), (" padded", "a leading space"), ("padded ", "a trailing space")):
        status, _ = request("PATCH", API + f"files/{file_id('plain.txt')}/tags?format=json", {"add": [tag], "remove": []},
                            {"OCS-APIRequest": "true", "Content-Type": "application/json"})
        expect(status, 400, f"status of adding a tag with {what}")
    expect(server_tags("plain.txt"), ["Grün"], "server tags after the rejected tags")

    print("A local addition next to an existing tag reaches the server")
    set_local_tags(first, "plain.txt", ["Grün", "added"])
    sync(first)
    expect(server_tags("plain.txt"), ["Grün", "added"], "server tags of plain after a local addition")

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

    test_system_tags(first)

    print("All end-to-end checks passed")


def test_system_tags(first):
    both = ("--personal-tags", "--shared-tags")
    third = os.path.join(WORKDIR, "third")

    print("System tags assigned on the server appear locally as shared: tags")
    team = create_system_tag("Team")
    sync(first, both)
    assign_system_tag("docs/report.txt", team)
    sync(first, both)
    expect(local_tags(first, "docs/report.txt", "shared:"), ["shared:Team"], "local shared tags of report")
    expect(server_tags("docs/report.txt"), ["local", "project", "remote"], "personal tags of report stay as they were")

    print("Local shared: tags reach the server, new tags are created")
    set_local_tags(first, "plain.txt", local_tags(first, "plain.txt") + ["shared:Release", "shared:team"])
    sync(first, both)
    expect(system_tags("plain.txt"), ["Release", "Team"], "system tags of plain")
    sync(first, both)
    expect(local_tags(first, "plain.txt", "shared:"), ["shared:Release", "shared:Team"], "local spelling follows the server")
    expect(server_tags("plain.txt"), ["Grün", "added"], "personal tags of plain stay as they were")

    print("Removals propagate both ways")
    set_local_tags(first, "docs/report.txt", [tag for tag in local_tags(first, "docs/report.txt") if tag != "shared:Team"])
    sync(first, both)
    expect(system_tags("docs/report.txt"), [], "system tags of report after a local removal")
    request("DELETE", f"/remote.php/dav/systemtags-relations/files/{file_id('plain.txt')}/{team}")
    sync(first, both)
    expect(local_tags(first, "plain.txt", "shared:"), ["shared:Release"], "local shared tags after a server removal")

    print("A server-side rename becomes a local rename")
    rename_system_tag(team, "Crew")
    assign_system_tag("new.txt", team)
    sync(first, both)
    expect(local_tags(first, "new.txt", "shared:"), ["shared:Crew"], "local shared tags of new after the rename")

    print("Hidden tags: synchronized for an admin who enables them, invisible to others")
    retention = create_system_tag("Retention", visible=False)
    put("admin.txt", b"admin", ADMIN)
    assign_system_tag("admin.txt", retention, ADMIN)
    sync(third, ("--shared-tags",), ADMIN)
    expect(local_tags(third, "admin.txt"), [], "admin without hidden tags enabled")
    sync(third, ("--shared-tags", "--hidden-tags"), ADMIN)
    expect(local_tags(third, "admin.txt"), ["hidden:Retention"], "admin with hidden tags enabled")
    set_local_tags(third, "admin.txt", [])
    sync(third, ("--shared-tags", "--hidden-tags"), ADMIN)
    expect(system_tags("admin.txt", ADMIN, visible=False), [], "hidden tags of admin.txt after a local removal")
    log = sync(first, both + ("--hidden-tags",))
    expect("Hidden tags are not synchronized" in log, True, "a non-admin is told hidden tags are not synchronized")
    expect(local_tags(first, "plain.txt", "hidden:"), [], "a non-admin gets no hidden tags")


if __name__ == "__main__":
    try:
        main()
    except Failure as failure:
        print(f"FAILED: {failure}", file=sys.stderr)
        sys.exit(1)

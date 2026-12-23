"""Imports documents into a running paperless-ngx and saves what comes out.

Usage: reference.py <documents> <results> [configuration as JSON] [name...]

The address and the login come from REFERENCE_URL, REFERENCE_USER and
REFERENCE_PASSWORD. The script uses only the public API. The results have the
form of the program `depaper-processing`, so that `compare.py` reads both.
"""

import base64
import json
import os
import pathlib
import sys
import time
import urllib.error
import urllib.request
import uuid

URL = os.environ["REFERENCE_URL"].rstrip("/")
LOGIN = f"{os.environ['REFERENCE_USER']}:{os.environ['REFERENCE_PASSWORD']}"
HEADERS = {
    "Authorization": "Basic " + base64.b64encode(LOGIN.encode()).decode(),
    "Accept": "application/json; version=9",
}


def request(method, path, body=None, content_type=None):
    headers = dict(HEADERS)
    if content_type:
        headers["Content-Type"] = content_type
    call = urllib.request.Request(URL + path, body, headers, method=method)
    with urllib.request.urlopen(call, timeout=120) as answer:
        return answer.read()


def send(method, path, value):
    return request(method, path, json.dumps(value).encode(), "application/json")


def get(path):
    return json.loads(request("GET", path))


def upload(path):
    boundary = uuid.uuid4().hex
    head = (
        f"--{boundary}\r\n"
        f'Content-Disposition: form-data; name="document"; filename="{path.name}"\r\n'
        "Content-Type: application/octet-stream\r\n\r\n"
    )
    body = head.encode() + path.read_bytes() + f"\r\n--{boundary}--\r\n".encode()
    kind = f"multipart/form-data; boundary={boundary}"
    return json.loads(request("POST", "/api/documents/post_document/", body, kind))


def wait_for(task_id):
    """Returns only the state and the document. The other fields of a failed
    task can contain lines of the source."""
    while True:
        tasks = get(f"/api/tasks/?task_id={task_id}")
        if tasks and tasks[0]["status"] in ("SUCCESS", "FAILURE"):
            return tasks[0]["status"], tasks[0]["related_document"]
        time.sleep(0.2)


def run(path, folder):
    started = time.monotonic()
    try:
        state, document = wait_for(upload(path))
    except urllib.error.HTTPError as error:
        return {"error": f"the upload was refused with status {error.code}"}
    seconds = round(time.monotonic() - started, 1)
    if state == "FAILURE":
        return {"error": "the import failed", "seconds": seconds}
    known = get(f"/api/documents/{document}/")
    metadata = get(f"/api/documents/{document}/metadata/")
    (folder / "text.txt").write_text(known["content"])
    if metadata["has_archive_version"]:
        archive = request("GET", f"/api/documents/{document}/download/")
        (folder / "archive.pdf").write_bytes(archive)
    # The same file can be imported again with another configuration.
    request("DELETE", f"/api/documents/{document}/")
    send("POST", "/api/trash/", {"action": "empty", "documents": [document]})
    return {
        "seconds": seconds,
        "has_archive": metadata["has_archive_version"],
        "page_count": known.get("page_count"),
        "media_type": metadata["original_mime_type"],
    }


def main():
    documents, results = map(pathlib.Path, sys.argv[1:3])
    if len(sys.argv) > 3:
        send("PATCH", "/api/config/1/", json.loads(sys.argv[3]))
    names = sys.argv[4:]
    for path in sorted(documents.iterdir()):
        if path.name == "facts.json" or names and path.name not in names:
            continue
        folder = results / path.name
        folder.mkdir(parents=True, exist_ok=True)
        result = run(path, folder)
        (folder / "result.json").write_text(json.dumps(result, indent=2) + "\n")
        print(path.name, result, flush=True)


main()

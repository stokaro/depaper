"""Imports the test documents into a running paperless-ngx and saves what comes out.

Usage: reference.py <documents> <results> [configuration as JSON]

The address and the login come from REFERENCE_URL, REFERENCE_USER and
REFERENCE_PASSWORD. The script uses only the public API.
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
    while True:
        tasks = get(f"/api/tasks/?task_id={task_id}")
        if tasks and tasks[0]["status"] in ("SUCCESS", "FAILURE"):
            return tasks[0]
        time.sleep(0.2)


def run(path, results):
    started = time.monotonic()
    try:
        task = wait_for(upload(path))
    except urllib.error.HTTPError as error:
        return {"error": f"the upload was refused with status {error.code}"}
    seconds = time.monotonic() - started
    if task["status"] == "FAILURE":
        # The reason is not stored: it is a text of the reference.
        return {"error": "the import failed", "seconds": round(seconds, 1)}
    document = task["related_document"]
    content = get(f"/api/documents/{document}/")["content"]
    metadata = get(f"/api/documents/{document}/metadata/")
    (results / f"{path.name}.txt").write_text(content)
    if metadata["has_archive_version"]:
        archive = request("GET", f"/api/documents/{document}/download/")
        (results / f"{path.name}.pdf").write_bytes(archive)
    return {"seconds": round(seconds, 1), "archive": metadata["has_archive_version"]}


def main():
    documents, results = map(pathlib.Path, sys.argv[1:3])
    results.mkdir(parents=True, exist_ok=True)
    if len(sys.argv) > 3:
        request("PATCH", "/api/config/1/", sys.argv[3].encode(), "application/json")
    outcome = {}
    for path in sorted(documents.iterdir()):
        if path.name == "facts.json":
            continue
        outcome[path.name] = run(path, results)
        print(path.name, outcome[path.name], flush=True)
    (results / "outcome.json").write_text(json.dumps(outcome, indent=2) + "\n")


main()

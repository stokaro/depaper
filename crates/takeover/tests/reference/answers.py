"""Writes what the API of a filled paperless-ngx answers about every object.

The result is for the comparison after a takeover. README.md in this directory
explains how to run it.
"""

import base64
import hashlib
import json
import os
import sys
import urllib.error
import urllib.request

SERVER = os.environ.get("REFERENCE_SERVER", "http://reference:8000")
PASSWORD = os.environ["REFERENCE_PASSWORD"]
USERS = ["admin", "anna", "bert"]
RESOURCES = [
    "config", "correspondents", "custom_fields", "document_types", "documents", "groups",
    "mail_accounts", "mail_rules", "ocr_templates", "processed_mail", "saved_views",
    "share_link_bundles", "share_links", "storage_paths", "tags", "tasks", "trash", "users",
    "workflow_actions", "workflow_triggers", "workflows",
]
PARTS_OF_A_DOCUMENT = ["history", "metadata", "notes", "share_links"]
FILES_OF_A_DOCUMENT = ["download", "download/?original=true", "thumb"]


def get(user, path):
    """The status and the bytes of an answer. A page of the web interface has none."""
    pair = base64.b64encode(f"{user}:{PASSWORD}".encode()).decode()
    headers = {"Accept": "application/json; version=10", "Authorization": f"Basic {pair}"}
    if path.partition("/?")[0].endswith(("download", "thumb")):
        headers["Accept"] = "*/*"
    try:
        with urllib.request.urlopen(urllib.request.Request(SERVER + path, headers=headers)) as answer:
            is_page = answer.headers.get("Content-Type", "").startswith("text/html")
            return answer.status, b"" if is_page else answer.read()
    except urllib.error.HTTPError as error:
        # The text of other errors can show parts of the program.
        return error.code, error.read() if error.code in (400, 403) else b""


def in_order(value):
    """The reference returns permissions in another order after each start."""
    if isinstance(value, dict):
        return {
            key: sorted(item) if key.endswith("permissions") and isinstance(item, list) else in_order(item)
            for key, item in value.items()
        }
    return [in_order(item) for item in value] if isinstance(value, list) else value


answers = {}


def record(user, path):
    status, content = get(user, path)
    try:
        body = json.loads(content) if content else None
    except ValueError:
        body = content.decode()
    answers[f"{user} {path}"] = {"status": status, "body": in_order(body)}
    return body if status == 200 else None


for user in USERS:
    record(user, "/api/ui_settings/")
    for resource in RESOURCES:
        order = "&ordering=id" if resource == "documents" else ""
        rows = record(user, f"/api/{resource}/?page_size=1000{order}")
        rows = rows.get("results", []) if isinstance(rows, dict) else rows or []
        for row in rows:
            if resource not in ("config", "processed_mail", "trash"):
                record(user, f"/api/{resource}/{row['id']}/")
            if resource != "documents":
                continue
            for part in PARTS_OF_A_DOCUMENT:
                record(user, f"/api/documents/{row['id']}/{part}/")
            for part in FILES_OF_A_DOCUMENT if user == "admin" else []:
                path = f"/api/documents/{row['id']}/{part}" + ("" if "?" in part else "/")
                status, content = get(user, path)
                answers[f"{user} {path}"] = {"status": status, "sha256": hashlib.sha256(content).hexdigest()}

# A task has the number of the process and similar values. Only the traces of the
# program must not get into this file, and fill.py lets no task fail.
assert "Traceback" not in json.dumps(answers)
lines = (f"{json.dumps(key)}: {json.dumps(answers[key], ensure_ascii=False, sort_keys=True)}" for key in sorted(answers))
sys.stdout.write("{\n" + ",\n".join(lines) + "\n}\n")

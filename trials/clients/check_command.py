"""Exercise paperless-cli 2.1.4 against one fresh, disposable test archive."""

import http.client
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlsplit


def sign_in(target, user):
    credentials = {"username": user, "password": os.environ["TEST_PASSWORD"]}
    for _ in range(110):
        session = http.client.HTTPConnection(target.hostname, target.port, timeout=15)
        try:
            session.request(
                "POST", "/api/token/", json.dumps(credentials),
                {"Content-Type": "application/json"},
            )
            response = session.getresponse()
            if response.status == 200:
                return json.load(response)["token"]
            if response.status < 500:
                raise RuntimeError("Test sign-in failed")
        except (OSError, http.client.HTTPException):
            pass
        finally:
            session.close()
        time.sleep(1)
    raise TimeoutError("Test server did not start")


site, user, sample = sys.argv[1:]
target = urlsplit(site)
if not (
    target.hostname == "127.0.0.1" and site == f"http://127.0.0.1:{target.port}"
):
    raise ValueError("Use the local test server or the isolated reference service")
if not __debug__:
    raise RuntimeError("Leave assertions on")
release = subprocess.check_output(["paperless", "--version"], text=True).split()
if release[-1] != "2.1.4":
    raise RuntimeError("Use paperless-cli 2.1.4")

token = sign_in(target, user)
with tempfile.TemporaryDirectory() as work:
    env = {
        "PAPERLESS_URL": site,
        "PAPERLESS_TOKEN": token,
        "HOME": work,
        "PATH": os.environ["PATH"],
    }

    def cli(*args):
        reply = subprocess.run(
            ["paperless", "--json", *args],
            capture_output=True, env=env, cwd=work, timeout=90,
        )
        print(*args[:2], reply.returncode)
        if reply.returncode:
            raise RuntimeError(f"Failed to run {args[0]} {args[1]}")
        return json.loads(reply.stdout)["data"]

    if cli("document", "list")["count"] != 0:
        raise ValueError("This trial needs an empty archive")
    path = Path(sample).resolve()
    ticket = cli("document", "upload", str(path), "--title", "Greenhouse service")
    deadline = time.monotonic() + 180
    while True:
        tasks = cli("task", "list")
        task = next((item for item in tasks if item["task_id"] == ticket), None)
        if task and task["status"].lower() in {"success", "failure", "revoked"}:
            assert task["status"].lower() == "success"
            break
        if time.monotonic() >= deadline:
            raise TimeoutError("The upload did not finish")
        time.sleep(1)

    [stored] = cli("document", "list")["results"]
    assert stored["title"] == "Greenhouse service"
    pk = str(stored["id"])
    deadline = time.monotonic() + 30
    while True:
        found = cli("document", "search", "Marlowe")
        if found["count"]:
            assert str(found["results"][0]["id"]) == pk
            break
        if time.monotonic() >= deadline:
            raise TimeoutError("Unable to find the test upload")
        time.sleep(1)

    cli("document", "download", pk, "--original", "--output-dir", work)
    [copy] = Path(work).glob("*.pdf")
    assert copy.read_bytes() == path.read_bytes()
    cli("document", "update", pk, "--title", "Greenhouse inspection")
    assert cli("document", "get", pk)["title"] == "Greenhouse inspection"
print("All checks passed")

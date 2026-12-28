"""Check two local monitors with an invented document and a fresh test archive."""

import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path


def wait(description, seconds, attempt):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            if result := attempt():
                return result
        except urllib.error.HTTPError as error:
            if error.code < 500:
                raise
        except (urllib.error.URLError, ConnectionError, TimeoutError):
            pass
        time.sleep(2)
    raise TimeoutError(f"Gave up waiting for {description}")


def request(url, auth=None, data=None, media="application/json"):
    headers = {"Authorization": auth} if auth else {}
    if data is not None:
        headers["Content-Type"] = media
        if not isinstance(data, bytes):
            data = json.dumps(data).encode()
    req = urllib.request.Request(url, data, headers)
    with urllib.request.urlopen(req, timeout=60) as reply:
        return json.load(reply)


site, user, sample, home = sys.argv[1:]
if not __debug__ or site != "http://reference:8000" or home != "http://home:8123":
    raise ValueError("Use the disposable test network with assertions on")

login = {"username": user, "password": os.environ["TEST_PASSWORD"]}
api_token = wait("the archive", 180, lambda: request(site + "/api/token/", data=login))["token"]


def archive(path, body=None, media="application/json"):
    return request(site + "/api/" + path, "Token " + api_token, body, media)


assert archive("documents/")["count"] == 0
boundary = os.urandom(16).hex()
body = (
    f'--{boundary}\r\nContent-Disposition: form-data; name="document"; filename="sample.pdf"\r\n'
    "Content-Type: application/pdf\r\n\r\n"
).encode() + Path(sample).read_bytes() + f"\r\n--{boundary}--\r\n".encode()
ticket = archive("documents/post_document/", body, f"multipart/form-data; boundary={boundary}")
for _ in range(180):
    tasks = archive("tasks/?task_id=" + urllib.parse.quote(ticket))["results"]
    if tasks:
        status = tasks[0]["status"].upper()
        if status in ("FAILURE", "REVOKED"):
            raise RuntimeError("The test import failed")
        if status == "SUCCESS":
            break
    time.sleep(1)
else:
    raise TimeoutError("The import did not finish")
assert archive("documents/")["count"] == 1
print("One document stored")

with tempfile.TemporaryDirectory() as work:
    key = Path(work) / "token"
    key.write_text(api_token, encoding="utf-8")
    program = "prometheus-paperless-exporter"
    process = subprocess.Popen([
        program, "--web.listen-address=127.0.0.1:8081", "--paperless_url=" + site,
        "--paperless_auth_token_file=" + str(key),
    ], stderr=subprocess.DEVNULL)
    try:
        for _ in range(30):
            if process.poll() is not None:
                raise RuntimeError("The exporter stopped")
            try:
                with urllib.request.urlopen("http://127.0.0.1:8081/metrics", timeout=70) as stream:
                    lines = stream.read().decode().splitlines()
                break
            except urllib.error.URLError:
                time.sleep(1)
        else:
            raise TimeoutError("No metrics")
        readings = {}
        for line in lines:
            if line.startswith("paperless_"):
                name, value = line.rsplit(" ", 1)
                name = name.split("{", 1)[0]
                readings.setdefault(name, []).append(float(value))
        print("Exporter metric names", len(readings))
        for name in ("paperless_documents", "paperless_statistics_documents_total"):
            print(name, readings[name])
            assert readings[name] == [1]
        print("Characters", readings["paperless_statistics_character_count"])
        print("Warnings", readings["paperless_warnings_total"])
        assert sum(readings["paperless_warnings_total"]) == 0
    finally:
        process.terminate()
        process.wait(timeout=10)


wait("Home Assistant", 300, lambda: request(home + "/api/onboarding"))
account = {
    "name": "Tester",
    "username": "tester",
    "password": os.urandom(18).hex(),
    "language": "en",
    "client_id": home + "/",
}
code = request(home + "/api/onboarding/users", data=account)["auth_code"]
grant = {"grant_type": "authorization_code", "code": code, "client_id": home + "/"}
reply = request(
    home + "/auth/token",
    data=urllib.parse.urlencode(grant).encode(),
    media="application/x-www-form-urlencoded",
)


def assistant(path, data=None):
    return request(home + "/api/" + path, "Bearer " + reply["access_token"], data)


release = assistant("config")["version"]
print("Home Assistant", release)
assert release == "2026.12.3"
known = {state["entity_id"] for state in assistant("states")}
flow = assistant("config/config_entries/flow", {"handler": "paperless_ngx"})
answer = assistant(
    f"config/config_entries/flow/{flow['flow_id']}",
    {"url": site, "api_key": api_token, "verify_ssl": False},
)
print("Setup", answer["type"])
assert answer["type"] == "create_entry"


def document_sensors():
    prefix = "sensor.http_reference_8000_"
    found = {
        row["entity_id"].removeprefix(prefix): row["state"]
        for row in assistant("states")
        if row["entity_id"] not in known and row["entity_id"].startswith(prefix)
    }
    if found.get("total_documents") == "1" and found.get("status_database") == "ok":
        return found
    return None


sensors = wait("the document count and database status", 90, document_sensors)
print("Sensors", dict(sorted(sensors.items())))
print("All checks passed")

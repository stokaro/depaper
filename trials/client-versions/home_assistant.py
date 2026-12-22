"""Connect a new Home Assistant to the fake server and print what it shows."""

import json
import os
import time
import urllib.error
import urllib.parse
import urllib.request

from fake_server import TOKEN

HOME = os.environ["HOME_ASSISTANT_URL"]
SERVER = os.environ["SERVER_URL"]
CLIENT_ID = f"{HOME}/"


def call(path: str, body: object = None, token: str | None = None, form: bool = False) -> object:
    headers = {"Authorization": f"Bearer {token}"} if token else {}
    data = None
    if body is not None:
        data = urllib.parse.urlencode(body).encode() if form else json.dumps(body).encode()
        headers["Content-Type"] = "application/x-www-form-urlencoded" if form else "application/json"
    request = urllib.request.Request(HOME + path, data=data, headers=headers)
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)


def wait(description: str, seconds: int, attempt) -> object:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            if result := attempt():
                return result
        except (urllib.error.URLError, ConnectionError, TimeoutError):
            pass
        time.sleep(2)
    raise SystemExit(f"Home Assistant: gave up waiting for {description}")


wait("the start", 300, lambda: call("/api/onboarding"))
account = {"name": "Tester", "username": "tester", "password": "synthetic", "language": "en", "client_id": CLIENT_ID}
code = call("/api/onboarding/users", account)["auth_code"]
grant = {"grant_type": "authorization_code", "code": code, "client_id": CLIENT_ID}
token = call("/auth/token", grant, form=True)["access_token"]



def entity_ids() -> set[str]:
    return {state["entity_id"] for state in call("/api/states", token=token)}


print("Home Assistant", call("/api/config", token=token)["version"])
known = entity_ids()
flow = call("/api/config/config_entries/flow", {"handler": "paperless_ngx"}, token)
answer = call(f"/api/config/config_entries/flow/{flow['flow_id']}",
              {"url": SERVER, "api_key": TOKEN, "verify_ssl": False}, token)
print("setup:", answer["type"], answer.get("errors") or "")
if answer["type"] != "create_entry":
    raise SystemExit(1)


def entry_states() -> list[dict]:
    states = [state for state in call("/api/states", token=token) if state["entity_id"] not in known]
    updates = [state for state in states if state["entity_id"].startswith("update.")]
    return states if updates and updates[0]["state"] != "unknown" else []


try:
    states = wait("the entities", 60, entry_states)
finally:
    entries = call("/api/config/config_entries/entry?domain=paperless_ngx", token=token)
    print("entry:", entries[0]["state"], entries[0].get("reason") or "")
for state in states:
    if state["entity_id"].startswith("update."):
        attributes = state["attributes"]
        print("update entity:", state["state"], {key: attributes.get(key) for key in ("installed_version", "latest_version")})
print("sensors:", sum(state["entity_id"].startswith("sensor.") for state in states))

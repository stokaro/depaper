"""Use three clients with accounts that may not do everything.

An administrator makes two documents. Both accounts may view one, and nobody else may see
the other. The reader has only rights to view, the writer also to add and to change. Each
client then tries the same steps with each account, and the table at the end must be as
below. The clients are pypaperless 6.0.4, paperless-ngx-mcp 3.6.1 and paperless-cli 2.1.4.
"""

import asyncio
import base64
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import urlsplit

import httpx
from pypaperless import PaperlessClient
from pypaperless.models.tasks import TaskStatus

KINDS = ["document", "tag", "correspondent", "documenttype", "storagepath", "customfield"]
KINDS += ["savedview", "note", "uisettings", "paperlesstask"]
VIEW = [f"view_{kind}" for kind in KINDS]
WRITE = [f"{way}_{kind}" for way in ("add", "change") for kind in ("document", "note")]

STEPS = [
    "list", "search", "download", "open hidden", "download hidden",
    "upload", "see own upload", "rename own", "rename shared", "rename hidden",
]
READER = ["1", "1", "same bytes", "refused", "refused", "refused", "-", "-", "refused", "refused"]
WRITER = [
    "1", "1", "same bytes", "refused", "refused", "done", "2", "done", "refused", "refused",
]


class Refused(Exception):
    """The client says that a request failed."""


class Library:
    name = "pypaperless"

    def __init__(self, site, token, work):
        self.site, self.token = site, token

    def run(self, step):
        async def inner():
            async with PaperlessClient(self.site, self.token) as client:
                try:
                    return await step(client)
                except Exception as error:  # The library has many kinds of errors.
                    raise Refused(type(error).__name__) from error

        return asyncio.run(inner())

    def list(self):
        async def step(client):
            return [document.id for document in await client.documents.as_list()]

        return self.run(step)

    def search(self, word):
        async def step(client):
            return [document.id async for document in client.documents.search(word)]

        return self.run(step)

    def title(self, number):
        async def step(client):
            return (await client.documents(number)).title

        return self.run(step)

    def download(self, number):
        async def step(client):
            return (await client.documents.download(number, original=True)).content

        return self.run(step)

    def upload(self, path, title):
        async def step(client):
            draft = client.documents.create(
                document=path.read_bytes(), filename=path.name, title=title
            )
            ticket = await client.documents.save(draft)
            async with asyncio.timeout(180):
                while True:
                    task = await client.tasks(ticket)
                    if task.status == TaskStatus.SUCCESS:
                        [number] = task.related_document_ids
                        return number
                    if task.status in (TaskStatus.FAILURE, TaskStatus.REVOKED):
                        raise RuntimeError("the upload failed")
                    await asyncio.sleep(1)

        return self.run(step)

    def rename(self, number, title):
        async def step(client):
            document = await client.documents(number)
            document.title = title
            await client.documents.update(document)

        self.run(step)


class Tools:
    name = "paperless-ngx-mcp"

    def __init__(self, site, token, work):
        self.env = {
            "PATH": os.environ["PATH"], "HOME": work,
            "PAPERLESS_URL": site, "PAPERLESS_API_KEY": token,
        }

    def call(self, tool, **arguments):
        messages = [
            {"id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "trial", "version": "1"},
            }},
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": {"name": tool, "arguments": arguments}},
        ]
        with subprocess.Popen(
            ["paperless-ngx-mcp", "--profile", "full"], env=self.env,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
        ) as client:
            for message in messages:
                client.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
            client.stdin.flush()
            for line in client.stdout:
                reply = json.loads(line)
                if reply.get("id") == 2:
                    break
            client.kill()
        if "error" in reply or reply["result"].get("isError"):
            raise Refused(tool)
        piece = reply["result"]["content"][0]
        if piece["type"] == "resource":
            return piece["resource"]["blob"]
        if piece["text"] == "No documents found":
            return {"results": []}
        return json.loads(piece["text"])

    def list(self):
        return [document["id"] for document in self.call("list_documents")["results"]]

    def search(self, word):
        found = self.call("search_documents", query=word)
        return [document["id"] for document in found["results"]]

    def title(self, number):
        return self.call("get_document", id=number)["title"]

    def download(self, number):
        return base64.b64decode(self.call("download_document", id=number, original=True))

    def upload(self, path, title):
        reply = self.call(
            "post_document", filename=path.name, title=title, poll=True,
            file=base64.b64encode(path.read_bytes()).decode(), poll_timeout_seconds=180,
        )
        if reply["status"] != "success":
            raise Refused(reply["status"])
        return reply["document_id"]

    def rename(self, number, title):
        self.call("update_document", id=number, title=title)


class Command:
    name = "paperless-cli"

    def __init__(self, site, token, work):
        self.work = Path(work)
        self.env = {
            "PATH": os.environ["PATH"], "HOME": work,
            "PAPERLESS_URL": site, "PAPERLESS_TOKEN": token,
        }

    def call(self, *arguments):
        reply = subprocess.run(
            ["paperless", "--json", *arguments],
            capture_output=True, env=self.env, cwd=self.work, timeout=90,
        )
        if reply.returncode:
            raise Refused(" ".join(arguments[:2]))
        return json.loads(reply.stdout)["data"]

    def list(self):
        return [document["id"] for document in self.call("document", "list")["results"]]

    def search(self, word):
        found = self.call("document", "search", word)
        return [document["id"] for document in found["results"]]

    def title(self, number):
        return self.call("document", "get", str(number))["title"]

    def download(self, number):
        with tempfile.TemporaryDirectory(dir=self.work) as folder:
            self.call("document", "download", str(number), "--original", "--output-dir", folder)
            files = list(Path(folder).iterdir())
            if len(files) != 1:
                raise Refused("no file")
            return files[0].read_bytes()

    def upload(self, path, title):
        ticket = self.call("document", "upload", str(path), "--title", title)
        for _ in range(180):
            tasks = self.call("task", "list")
            task = next((task for task in tasks if task["task_id"] == ticket), None)
            status = task["status"].lower() if task else ""
            if status == "success":
                [number] = [n for n in self.list() if self.title(n) == title]
                return number
            if status in ("failure", "revoked"):
                raise Refused(status)
            subprocess.run(["sleep", "1"], check=True)
        raise TimeoutError("the upload did not end")

    def rename(self, number, title):
        self.call("document", "update", str(number), "--title", title)


def attempt(step):
    try:
        return step()
    except Refused:
        return "refused"


def steps(client, shared, hidden, data, own):
    """Returns the result of each step in the order of STEPS."""
    title = f"Report of {client.name}"
    made = []

    def upload():
        made.append(client.upload(own, title))
        return "done"

    def same_bytes(number):
        return "same bytes" if client.download(number) == data else "other bytes"

    def rename(number):
        client.rename(number, f"{title}, read")
        return "done"

    def count(numbers):
        # Nobody may see the hidden document, and an upload belongs to its account.
        assert hidden not in numbers and shared in numbers, numbers
        return str(len(numbers))

    yield attempt(lambda: count(client.list()))
    yield attempt(lambda: count(client.search("Marlowe")))
    yield attempt(lambda: same_bytes(shared))
    yield attempt(lambda: client.title(hidden))
    yield attempt(lambda: same_bytes(hidden))
    yield attempt(upload)
    yield attempt(lambda: count(client.list())) if made else "-"
    yield attempt(lambda: rename(made[0])) if made else "-"
    yield attempt(lambda: rename(shared))
    yield attempt(lambda: rename(hidden))


class Administrator:
    def __init__(self, site, password):
        self.http = httpx.Client(base_url=site, trust_env=False, timeout=60)
        self.password = password
        self.http.headers["Authorization"] = f"Token {self.token('admin')}"

    def token(self, user):
        reply = self.http.post(
            "/api/token/", json={"username": user, "password": self.password},
            headers={"Authorization": ""} if "Authorization" in self.http.headers else {},
        )
        reply.raise_for_status()
        return reply.json()["token"]

    def send(self, method, path, **content):
        reply = self.http.request(method, path, **content)
        reply.raise_for_status()
        return reply.json() if reply.content else None

    def user(self, name, permissions):
        body = {"username": name, "password": self.password, "user_permissions": permissions}
        return self.send("POST", "/api/users/", json=body)["id"]

    def document(self, path, title, viewers):
        files = {"document": (path.name, path.read_bytes(), "application/pdf")}
        ticket = self.send("POST", "/api/documents/post_document/", files=files,
                           data={"title": title})
        for _ in range(180):
            tasks = self.send("GET", f"/api/tasks/?task_id={ticket}")
            tasks = tasks["results"] if isinstance(tasks, dict) else tasks
            if tasks and tasks[0]["status"].lower() in ("success", "failure"):
                break
            subprocess.run(["sleep", "1"], check=True)
        [document] = [
            one for one in self.send("GET", "/api/documents/")["results"] if one["title"] == title
        ]
        rights = {"view": {"users": viewers, "groups": []}, "change": {"users": [], "groups": []}}
        self.send("PATCH", f"/api/documents/{document['id']}/",
                  json={"set_permissions": rights})
        return document["id"]

    def title(self, number):
        return self.send("GET", f"/api/documents/{number}/")["title"]


def main():
    if not __debug__:
        raise RuntimeError("Leave assertions on")
    site, shared_file, hidden_file = sys.argv[1:]
    target = urlsplit(site)
    if target.hostname != "127.0.0.1" or site != f"http://127.0.0.1:{target.port}":
        raise ValueError("Use a disposable server on this computer")
    admin = Administrator(site, os.environ["TEST_PASSWORD"])
    if admin.send("GET", "/api/documents/")["count"]:
        raise ValueError("This trial needs an empty archive")
    users = {"reader": VIEW, "writer": VIEW + WRITE}
    numbers = [admin.user(name, rights) for name, rights in users.items()]
    shared = admin.document(Path(shared_file), "Shared letter", numbers)
    hidden = admin.document(Path(hidden_file), "Hidden letter", [])
    data = Path(shared_file).read_bytes()

    is_good = True
    print("| Client | Account |", " | ".join(STEPS), "|")
    for kind in (Library, Tools, Command):
        for user, expected in (("reader", READER), ("writer", WRITER)):
            with tempfile.TemporaryDirectory() as work:
                client = kind(site, admin.token(user), work)
                path = Path(work) / "report.txt"
                path.write_text(f"A report of the {user}, sent with {kind.name}\n")
                found = list(steps(client, shared, hidden, data, path))
            wanted = list(expected)
            # Each client adds one document for the writer.
            if user == "writer":
                before = (Library, Tools, Command).index(kind)
                wanted[0] = str(1 + before)
                wanted[6] = str(2 + before)
            print(f"| {kind.name} | {user} |", " | ".join(found), "|")
            if [found[0], *found[2:]] != [wanted[0], *wanted[2:]]:
                print("  expected:", " | ".join(wanted))
                is_good = False
    titles = [admin.title(shared), admin.title(hidden)]
    assert titles == ["Shared letter", "Hidden letter"], titles
    if not is_good:
        sys.exit("A client got another result")
    print("All checks passed")


if __name__ == "__main__":
    main()

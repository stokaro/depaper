"""Exercise pypaperless 6.0.4 against one fresh, disposable test archive."""

import asyncio
import os
import sys
from importlib.metadata import version
from pathlib import Path
from urllib.parse import urlsplit

import httpx
from pypaperless import PaperlessClient
from pypaperless.models.tasks import TaskStatus


async def show_step(response):
    request = response.request
    print(request.method, request.url.path, response.status_code)


async def sign_in(session, site, user):
    # The test container can be running before the server is ready.
    credentials = {"username": user, "password": os.environ["TEST_PASSWORD"]}
    for _ in range(100):
        try:
            reply = await session.post(f"{site}/api/token/", json=credentials)
            if reply.status_code == 200:
                return reply.json()["token"]
            if reply.status_code < 500:
                raise RuntimeError("Test sign-in failed")
        except httpx.TransportError:
            pass
        await asyncio.sleep(1)
    raise TimeoutError("Test server did not start")


async def upload(client, data):
    draft = client.documents.create(
        document=data, filename="sample.pdf", title="Greenhouse service"
    )
    ticket = await client.documents.save(draft)
    async with asyncio.timeout(180):
        while True:
            task = await client.tasks(ticket)
            if task.status in (TaskStatus.FAILURE, TaskStatus.REVOKED):
                raise RuntimeError("The upload failed")
            if task.status == TaskStatus.SUCCESS:
                [pk] = task.related_document_ids
                return pk
            await asyncio.sleep(1)


async def check_document(client, data):
    pk = await upload(client, data)
    [stored] = await client.documents.as_list()
    assert stored.id == pk and stored.title == "Greenhouse service"
    download = await client.documents.download(pk, original=True)
    assert download.content == data
    async with asyncio.timeout(30):
        while True:
            found = [doc.id async for doc in client.documents.search("Marlowe")]
            if found:
                break
            await asyncio.sleep(1)
    assert found == [pk]

    stored.title = "Greenhouse inspection"
    await client.documents.update(stored)
    changed = await client.documents(pk)
    assert changed.title == "Greenhouse inspection"

    note = changed.notes.create(note="Pump checked")
    await changed.notes.save(note)
    [saved] = await changed.notes(force_request=True)
    assert saved.note == "Pump checked"

    field = client.custom_fields.create(name="Building", data_type="string")
    field_id = await client.custom_fields.save(field)
    building = await client.custom_fields(field_id)
    changed.custom_fields.add(building.draft_value("Orchard"))
    await client.documents.update(changed)
    latest = await client.documents(pk)
    entry = latest.custom_fields.get(field_id)
    assert entry.value == "Orchard" and entry.field == field_id


async def main():
    if not __debug__ or version("pypaperless") != "6.0.4":
        raise RuntimeError("Use pypaperless 6.0.4 and leave assertions on")
    site, user, sample = sys.argv[1:]
    target = urlsplit(site)
    if site != "http://reference:8000" and not (
        target.hostname == "127.0.0.1" and site == f"http://127.0.0.1:{target.port}"
    ):
        raise ValueError("Use the local test server or the isolated reference service")
    data = Path(sample).read_bytes()
    async with httpx.AsyncClient(trust_env=False, timeout=30) as session:
        token = await sign_in(session, site, user)
        session.event_hooks["response"].append(show_step)
        async with PaperlessClient(site, token, client=session) as client:
            print("Server", client.host_version, "API", client.host_api_version)
            if await client.documents.as_list() or await client.saved_views.as_list():
                raise ValueError("This trial needs an empty archive")

            # The library only reads saved views. Set up one through the API.
            made = await session.post(
                f"{site}/api/saved_views/",
                headers={"Authorization": f"Token {token}"},
                json={
                    "name": "Greenhouse",
                    "sort_field": "added",
                    "sort_reverse": True,
                    "filter_rules": [],
                },
            )
            made.raise_for_status()
            [view] = await client.saved_views.as_list()
            assert view.name == "Greenhouse"
            await check_document(client, data)
    print("All checks passed")


if __name__ == "__main__":
    asyncio.run(main())

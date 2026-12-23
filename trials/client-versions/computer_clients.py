"""Ask three client programs which server version they see."""

import asyncio
import json
import os
import subprocess

from fake_server import TOKEN

URL = os.environ["SERVER_URL"]


async def pypaperless() -> str:
    from pypaperless import PaperlessClient

    async with PaperlessClient(URL, TOKEN) as client:
        status = await client.status()
        latest = await client.remote_version()
        return (
            f"connects, host_version={client.host_version!r}, status.pngx_version={status.pngx_version!r}, "
            f"remote_version={latest.version!r} update_available={latest.update_available!r}"
        )


def mcp_server() -> str:
    """Talk to the MCP server over its standard input and output."""
    environment = os.environ | {"PAPERLESS_URL": URL, "PAPERLESS_API_KEY": TOKEN}
    process = subprocess.Popen(
        ["paperless-ngx-mcp", URL, TOKEN], env=environment, text=True,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    hello = {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "trial", "version": "1"}}
    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "get_system_status", "arguments": {}}},
    ]
    for message in messages:
        process.stdin.write(json.dumps(message) + "\n")
    process.stdin.flush()
    try:
        for line in process.stdout:
            answer = json.loads(line)
            if answer.get("id") == 2:
                text = answer["result"]["content"][0]["text"]
                try:
                    return f"connects, shows pngx_version={json.loads(text)['pngx_version']!r}"
                except ValueError:
                    return f"answer: {text[:200]}"
        return "no answer: " + process.stderr.read()[:300]
    finally:
        process.kill()


def command_line() -> str:
    environment = os.environ | {"PAPERLESS_URL": URL, "PAPERLESS_TOKEN": TOKEN}
    result = subprocess.run(["paperless", "status"], env=environment, capture_output=True, text=True, timeout=60)
    lines = [line.strip() for line in result.stdout.splitlines()]
    shown = [line for line in lines if line.startswith(("Paperless-ngx ", "Status ", "Action "))]
    return f"exit {result.returncode}, shows {shown}"


def report(name: str, run) -> None:
    try:
        print(f"{name}: {run()}", flush=True)
    except Exception as error:  # noqa: BLE001, a refusal is a result here
        print(f"{name}: FAILS with {type(error).__name__}: {str(error)[:200]}", flush=True)


report("pypaperless", lambda: asyncio.run(pypaperless()))
report("paperless-ngx-mcp", mcp_server)
report("paperless-cli", command_line)

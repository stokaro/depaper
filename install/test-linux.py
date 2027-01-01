"""Start a trusted Linux trial ZIP on its native CI runner. Run at the repository root."""

import http.client
import json
import os
from pathlib import Path
import secrets
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time


def unpack(packer, package, folder):
    subprocess.run([packer, "--unpack", package, folder], check=True, env={"PATH": "/usr/bin:/bin"})
    for name in ("depaper", "ptah"):
        (folder / "program" / name).chmod(0o755)
    return folder / "program"


def get(port, path):
    client = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    try:
        client.request("GET", path)
        response = client.getresponse()
        if response.status != 200:
            raise RuntimeError(f"{path} returned {response.status}")
        return response.read()
    finally:
        client.close()


def start(root, config, inbox):
    # Like the activation test in apps/depaper/tests/server.rs, pass the
    # listening socket on descriptor 3. No port selection race or privileged port.
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        port = listener.getsockname()[1]
        server = subprocess.Popen(
            [
                "/bin/sh", "-ec", 'exec 3<&0 0</dev/null; export LISTEN_PID=$$; exec "$@"',
                "activate", "./program/depaper", "serve",
            ],
            cwd=root,
            env={**config, "LISTEN_FDS": "1"},
            stdin=listener,
        )
    try:
        if json.loads(get(port, "/healthz")) != {"status": "ok"}:
            raise RuntimeError("The installed server did not report a healthy archive")
        asset = "licenses/packages.md"
        if get(port, "/" + asset) != (root / "program/web" / asset).read_bytes():
            raise RuntimeError("The installed web interface differs from the package")
        deadline = time.monotonic() + 90
        while inbox.exists():
            if server.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError("The installed server did not import the sample")
            time.sleep(0.25)
        if server.poll() is not None:
            raise RuntimeError("The installed server stopped during the trial")
        server.terminate()
        if server.wait(timeout=30) != 0:
            raise RuntimeError("The installed server failed to stop cleanly")
    finally:
        if server.poll() is None:
            server.kill()
            server.wait()


def check_archive(root, expected):
    database = (root / "data/depaper.sqlite3").as_uri()
    connection = sqlite3.connect(database + "?mode=ro", uri=True)
    try:
        rows = connection.execute("""
            SELECT d.id, f.id, COALESCE(f.original_path, printf('%07d.txt', f.id))
              FROM depaper_documents AS d
              LEFT JOIN depaper_document_files AS f
                ON f.id = d.current_file_id AND f.document_id = d.id
               AND d.deleted_at IS NULL AND f.deleted_at IS NULL AND f.mime_type = 'text/plain'
        """).fetchall()
        accounts = connection.execute(
            "SELECT username, is_active, is_superuser FROM depaper_users"
        ).fetchall()
    finally:
        connection.close()
    if accounts != [("trial", 1, 1)]:
        raise RuntimeError("Expected the trial administrator in the archive")
    if len(rows) != 1 or rows[0][1] is None:
        raise RuntimeError("Expected one active document with its current text file")
    folder = root / "media/documents/originals"
    files = [path for path in folder.iterdir() if path.name != ".depaper-archive"]
    if len(files) != 1 or files[0].name != rows[0][2] or files[0].read_bytes() != expected:
        raise RuntimeError("The stored original does not match the sample")
    return rows[0]


def recover(root, config, sample):
    program = root / "program"
    backup = root / "backup"
    backup.mkdir()
    key = root / "passphrase"
    key.write_text(secrets.token_hex(32) + "\n")
    key.chmod(0o600)
    protection = ["--passphrase-file", key]
    subprocess.run(
        [program / "depaper", "document_exporter", backup, "-z", "-zn", "letters.2026", *protection],
        cwd=root, env=config, check=True, timeout=120,
    )
    archive = backup / "letters.2026.zip"
    if not archive.is_file() or archive.stat().st_size == 0:
        raise RuntimeError("The trial export is missing")

    # No initial administrator in this installation. The account must
    # come from the backup, along with the letter.
    empty = root / "restored"
    empty.mkdir()
    destination = installation(empty, program, administrator=False)
    # A plain ZIP also imports successfully with --passphrase-file. Check
    # that the importer actually requires the passphrase for this backup.
    refusal = subprocess.run(
        [program / "depaper", "document_importer", archive],
        cwd=empty, env=destination, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120,
    )
    if refusal.returncode != 1 or b"this export needs a passphrase" not in refusal.stdout:
        raise RuntimeError("The trial backup did not require a passphrase")
    for args in (
        ["document_importer", archive, *protection],
        ["document_sanity_checker", "--fail-on-errors"],
    ):
        subprocess.run(
            [program / "depaper", *args], cwd=empty, env=destination, check=True, timeout=120,
        )
    check_archive(empty, sample)
    print("The protected ZIP restored the trial administrator and the original letter.")


def installation(root, program, administrator):
    for name in ("data", "media", "consume"):
        (root / name).mkdir()
    credentials = ""
    if administrator:
        credentials = f"PAPERLESS_ADMIN_USER=trial\nPAPERLESS_ADMIN_PASSWORD={secrets.token_hex(24)}\n"
    settings = root / "paperless.conf"
    environment = {"PATH": "/usr/bin:/bin", "TMPDIR": str(root)}
    folders = ""
    # The program finds its own folders and configuration beside itself. The
    # recovery runs the same program for an installation in another place.
    if program.parent != root:
        environment["PAPERLESS_CONFIGURATION_PATH"] = str(settings)
        folders = (
            f"PAPERLESS_DATA_DIR={root}/data\n"
            f"PAPERLESS_MEDIA_ROOT={root}/media\n"
            f"PAPERLESS_CONSUMPTION_DIR={root}/consume\n"
        )
    settings.write_text(
        f"{folders}"
        f"PAPERLESS_SCRATCH_DIR={root}/scratch\n"
        "PAPERLESS_CONSUMER_STABILITY_DELAY=0.1\n"
        "PAPERLESS_BIND_ADDR=127.0.0.1\n"
        "PAPERLESS_ALLOWED_HOSTS=127.0.0.1\n"
        f"{credentials}"
        f"PAPERLESS_SECRET_KEY={secrets.token_hex(32)}\n"
    )
    return environment


def trial(root, packer, package, sample):
    program = root / "program"
    config = installation(root, program, administrator=True)
    settings = root / "paperless.conf"
    before = settings.read_bytes()
    inbox = root / "consume/letter.txt"
    inbox.write_bytes(sample)
    unpack(packer, package, root / "first").rename(program)
    for name in ("depaper", "ptah"):
        subprocess.run([program / name, "--version"], check=True, cwd=root, env=config)
    start(root, config, inbox)
    stored = check_archive(root, sample)

    # Rehearse a directory replacement with the same build. Leave an
    # obsolete asset behind to tell a replacement from a copy over it.
    obsolete = program / "web/assets/old-trial.js"
    obsolete.touch(exist_ok=False)
    replacement = unpack(packer, package, root / "second")
    program.rename(root / "previous")
    replacement.rename(program)
    if obsolete.exists() or settings.read_bytes() != before:
        raise RuntimeError("The program replacement left old files or changed settings")
    start(root, config, inbox)
    recover(root, config, sample)
    if check_archive(root, sample) != stored or settings.read_bytes() != before:
        raise RuntimeError("The restart changed the archive or settings")
    print("Both starts passed. The sample, document ID, original name and settings survived.")


if __name__ == "__main__":
    if os.geteuid() == 0:
        sys.exit("Run the trial as an ordinary user")
    _, tool, archive, letter = sys.argv
    with tempfile.TemporaryDirectory() as work:
        trial(Path(work).resolve(), Path(tool).resolve(), Path(archive).resolve(), Path(letter).read_bytes())

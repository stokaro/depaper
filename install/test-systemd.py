"""Install the Linux package on a host that runs systemd, and use it there.

Run it as root at the repository root, on a machine that nobody else uses:
it needs a free /opt/paperless, port 8000 and port 80.

    python3 -I install/test-systemd.py <package.zip> <letter.txt>
"""

import http.client
import json
import os
from pathlib import Path
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import time

HOME = Path("/opt/paperless")
UNITS = Path("/usr/local/lib/systemd/system")
CHANGES = Path("/etc/systemd/system/depaper.service.d")
PASSWORD = secrets.token_hex(24)


def run(*words, **options):
    return subprocess.run([str(word) for word in words], check=True, text=True, **options)


def output(*words):
    return run(*words, stdout=subprocess.PIPE).stdout.strip()


def expect(condition, problem):
    if not condition:
        raise RuntimeError(problem)


def wait_until(condition, problem, seconds=90):
    deadline = time.monotonic() + seconds
    while not condition():
        expect(time.monotonic() < deadline, problem)
        time.sleep(0.25)


def state(name, unit="depaper.service"):
    return output("systemctl", "show", "--property", name, "--value", unit)


def request(path, port=8000, body=None, token=None):
    client = http.client.HTTPConnection("127.0.0.1", port, timeout=60)
    headers = {"Accept": "application/json; version=10"}
    if token:
        headers["Authorization"] = f"Token {token}"
    if body is not None:
        body = json.dumps(body)
        headers["Content-Type"] = "application/json"
    try:
        client.request("GET" if body is None else "POST", path, body, headers)
        response = client.getresponse()
        return response.status, response.read()
    finally:
        client.close()


def is_healthy(port=8000):
    try:
        return request("/healthz", port)[0] == 200
    except OSError:
        return False


def start():
    run("systemctl", "start", "depaper.service")
    wait_until(is_healthy, "The service does not become healthy")


def log_of_this_start():
    run("journalctl", "--sync")
    invocation = state("InvocationID")
    return output("journalctl", "--output=cat", f"_SYSTEMD_INVOCATION_ID={invocation}")


def documents(token):
    status, answer = request("/api/documents/?fields=id&ordering=id", token=token)
    expect(status == 200, f"The list of documents returned {status}")
    return [document["id"] for document in json.loads(answer)["results"]]


def consume(name, content):
    account = HOME / "consume"
    draft = HOME / name
    draft.write_bytes(content)
    owner = account.stat()
    os.chown(draft, owner.st_uid, owner.st_gid)
    return draft.rename(account / name)


def stop_during_an_import(token, before):
    """The script before the import tells that an import runs, and never ends."""
    script = HOME / "wait.sh"
    script.write_text("#!/bin/sh\nexec sleep 86400\n")
    script.chmod(0o755)
    CHANGES.mkdir(parents=True)
    (CHANGES / "test.conf").write_text(
        "[Service]\n"
        f"Environment=PAPERLESS_PRE_CONSUME_SCRIPT={script}\n"
        "Environment=DEPAPER_ENABLE_CONSUME_SCRIPTS=true\n"
    )
    run("systemctl", "daemon-reload")
    run("systemctl", "restart", "depaper.service")
    wait_until(is_healthy, "The service does not start with the script")
    consume("second.txt", b"Invented letter about the bicycle shed.\n")
    running = ["pgrep", "--full", "sleep 86400"]
    wait_until(
        lambda: subprocess.run(running, stdout=subprocess.DEVNULL).returncode == 0,
        "The script before the import does not run",
    )
    run("systemctl", "stop", "depaper.service")
    result = [state(name) for name in ("Result", "ExecMainStatus", "ActiveState")]
    expect(result == ["success", "0", "inactive"], f"The stop ended with {result}")
    (CHANGES / "test.conf").unlink()
    script.unlink()
    run("systemctl", "daemon-reload")
    start()
    wait_until(
        lambda: len(documents(token)) == before + 1,
        "The interrupted import does not go on after the start",
    )


def check_sandbox():
    """Ordinary rights would allow each of these files."""
    process = state("MainPID")
    account = output("id", "--user", "paperless")
    open_folder = Path("/srv/depaper-open")
    open_folder.mkdir()
    open_folder.chmod(0o777)
    writes = {
        open_folder / "file": False,
        Path("/var/tmp/depaper-file"): True,
        HOME / "data/depaper-file": True,
        HOME / "media/depaper-file": True,
        HOME / "consume/.depaper-file": True,
        HOME / "depaper-file": False,
        HOME / "program/depaper-file": False,
    }
    # The folders of the program get open rights, so that only the sandbox is left.
    for folder in (HOME, HOME / "program"):
        folder.chmod(0o777)
    try:
        for path, is_allowed in writes.items():
            inside = ["nsenter", "--target", process, "--mount", "setpriv"]
            inside += ["--reuid", account, "--clear-groups", "touch", "--", path]
            result = subprocess.run(inside, stderr=subprocess.PIPE, text=True)
            expect((result.returncode == 0) == is_allowed, f"Write to {path}: {result}")
            if not is_allowed:
                expect("Read-only file system" in result.stderr, result.stderr)
        expect(not Path("/var/tmp/depaper-file").exists(), "The service shares /var/tmp")
    finally:
        for folder in (HOME, HOME / "program"):
            folder.chmod(0o755)
        for folder in ("data", "media"):
            (HOME / folder / "depaper-file").unlink(missing_ok=True)
        (HOME / "consume/.depaper-file").unlink(missing_ok=True)
        shutil.rmtree(open_folder)


def name_a_missing_program():
    """Nothing but `file` is on the search path, as after the removal of Tesseract."""
    tools = Path(tempfile.mkdtemp(prefix="tools-", dir="/srv"))
    tools.chmod(0o755)
    (tools / "file").symlink_to(output("sh", "-c", "command -v file"))
    (CHANGES / "test.conf").write_text(f"[Service]\nEnvironment=PATH={tools}\n")
    run("systemctl", "daemon-reload")
    run("systemctl", "restart", "depaper.service")
    wait_until(is_healthy, "The service does not start without Tesseract")
    log = log_of_this_start()
    lines = [line for line in log.splitlines() if "WARN" in line and "tesseract is not" in line]
    expect(len(lines) == 1, f"No warning names Tesseract:\n{log}")
    (CHANGES / "test.conf").unlink()
    (tools / "file").unlink()
    tools.rmdir()
    run("systemctl", "daemon-reload")


def originals():
    folder = HOME / "media/documents/originals"
    return {path.name: path.read_bytes() for path in folder.iterdir() if path.is_file()}


def update(package, work, token):
    """The same build stands for the next version. What counts is the replacement."""
    before = (documents(token), originals(), (HOME / "paperless.conf").read_bytes())
    leftover = HOME / "program/web/assets/of-the-old-version.js"
    leftover.touch()
    # An old installation can belong to its service, and a person can keep the
    # program of an earlier trial beside the new one.
    account = (HOME / "consume").stat()
    os.chown(HOME, account.st_uid, account.st_gid)
    HOME.chmod(0o770)
    kept = HOME / "program.old"
    kept.mkdir()
    (kept / "notes.txt").write_text("Invented notes\n")
    run("unzip", "-q", package, "-d", work / "second")
    run(work / "second/install.sh")
    wait_until(is_healthy, "The update does not start the service again")
    expect((kept / "notes.txt").is_file(), "The update deleted a folder of somebody else")
    shutil.rmtree(kept)
    names = {path.name for path in HOME.iterdir()}
    expect(not leftover.exists(), "A file of the old version is still there")
    expect(names == {"program", "paperless.conf", "data", "media", "consume"}, f"{names}")
    mode = HOME.stat()
    expect((mode.st_uid, mode.st_gid) == (0, account.st_gid), "The service can replace the program")
    expect(stat.S_IMODE(mode.st_mode) == 0o750, f"The home has the mode {mode.st_mode:o}")
    after = (documents(token), originals(), (HOME / "paperless.conf").read_bytes())
    expect(after == before, "The update changed the archive or the configuration")

    # A file of somebody else in the folder of the program stops an update.
    for foreign, owner in [("program/scans", account.st_uid), ("program/web/scans", account.st_uid),
                           ("program/backup", 0)]:
        foreign = HOME / foreign
        foreign.mkdir()
        os.chown(foreign, owner, -1)
        refused = subprocess.run([work / "second/install.sh"], stderr=subprocess.PIPE, text=True)
        expect(refused.returncode == 1 and str(foreign) in refused.stderr, refused.stderr)
        expect(foreign.is_dir() and is_healthy(), "The refused update changed something")
        foreign.rmdir()
    expect(names == {path.name for path in HOME.iterdir()}, "A refused update left something")


def port_of_the_socket():
    run("systemctl", "stop", "depaper.service")
    run("systemctl", "start", "depaper.socket")
    # The first request starts the service.
    wait_until(lambda: is_healthy(80), "No answer on the port that systemd has opened")
    expect(not is_healthy(8000), "The service listens on a second port")
    expect(state("User") == "paperless", "The service runs as another user")
    run("systemctl", "stop", "depaper.socket", "depaper.service")


def trial(package, letter):
    expect(not HOME.exists(), f"{HOME} exists already")
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        run("unzip", "-q", package, "-d", work / "first")
        run("systemd-analyze", "verify", "--man=no", work / "first/systemd/depaper.socket")
        run(work / "first/install.sh")
        with (HOME / "paperless.conf").open("a") as settings:
            settings.write(
                f"PAPERLESS_ADMIN_USER=trial\nPAPERLESS_ADMIN_PASSWORD={PASSWORD}\n"
                "PAPERLESS_CONSUMER_STABILITY_DELAY=0.1\n"
            )
        start()
        # Otherwise a process that reads a document could read other files too.
        expect("with less protection" not in log_of_this_start(),
               "The service keeps Landlock or seccomp from the processes for documents")
        status, answer = request(
            "/api/token/", body={"username": "trial", "password": PASSWORD}
        )
        expect(status == 200, f"The sign-in returned {status}")
        token = json.loads(answer)["token"]
        consume("first.txt", letter)
        wait_until(lambda: len(documents(token)) == 1, "The letter is not imported")
        expect(letter in originals().values(), "The stored original has other bytes")
        check_sandbox()
        stop_during_an_import(token, before=1)
        name_a_missing_program()
        update(package, work, token)
        port_of_the_socket()
    print("The installation, the interrupted import, the update and the socket work.")


if __name__ == "__main__":
    _, archive, sample = sys.argv
    if os.geteuid() != 0:
        sys.exit("Run this as root on a machine for tests")
    try:
        trial(Path(archive).resolve(), Path(sample).read_bytes())
    except BaseException:
        subprocess.run(["journalctl", "--no-pager", "--lines=200", "--unit=depaper.service"])
        raise
    finally:
        subprocess.run(["systemctl", "stop", "depaper.socket", "depaper.service"])

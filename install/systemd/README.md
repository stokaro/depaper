# Run one Linux service

The [service](depaper.service) runs the HTTP server, imports, folder watcher
and scheduled jobs. The matching [socket](depaper.socket) listens on
`127.0.0.1:80`. Only local clients can connect. For remote access, configure
a [reverse proxy](../../docs/reverse-proxy.md) and choose a free local port
in `ListenStream` if the proxy uses port 80. The socket takes precedence
over the [address settings](../../docs/settings.md#address-and-proxy).

These examples are for a systemd host. They assume that you built the
program and [web interface](../../web/README.md) and installed the tools in
[Contributing](../../CONTRIBUTING.md). You can also use a
[Linux trial package](../../docs/linux.md) from CI. There is no release
archive yet.

## Prepare a trial

Use an empty installation or a stopped, tested **copy**. For a copy, read
[Before you begin](../../docs/migration.md#before-you-begin) first. Keep
the original secret. Point all paths and database settings at the copy.
Check them before starting. Keep the trial away from a live inbox
and give it a separate, empty consumption folder. A successful import
removes the file from that folder.

Use a dedicated system account and group named `depaper`. The account
does not need a login shell or permission to bind a low port. The examples
use this layout under `/opt/paperless`.

| Path | Who can write | What goes there |
| --- | --- | --- |
| `program/` | Administrator | Executable `depaper`, migration tool `ptah` and built site in `web/` |
| `paperless.conf` | Administrator | Nonempty settings file, readable by the service group and the administrator |
| `data/`, `media/`, `consume/` | Service account | Database and indexes, document files, and incoming scans |

Keep the parent folder, program files and both units under administrator
control. For example, use root ownership and mode 0755 for the parent and
program directories, and `root:depaper` with mode 0640 for the configuration.
Create the three writable directories before starting. For an empty trial
use `depaper:depaper` with mode 0700 on each. Use these paths
in [the configuration file](../../docs/settings.md#configuration-file).
For a fresh installation also set a unique `PAPERLESS_SECRET_KEY` and
[create an administrator](../../docs/settings.md#first-administrator).

```ini
PAPERLESS_DATA_DIR=/opt/paperless/data
PAPERLESS_MEDIA_ROOT=/opt/paperless/media
PAPERLESS_CONSUMPTION_DIR=/opt/paperless/consume
PAPERLESS_BIND_ADDR=127.0.0.1
DEPAPER_PTAH=/opt/paperless/program/ptah
```

If your folders differ, change the file and `ReadWritePaths` together.
List any separate log, scratch or trash directory too. Use absolute paths.
Keep the program and configuration outside those directories. The service
has private temporary storage and cannot see home directories. Commands
you run outside the unit need the same account, working directory and
`PAPERLESS_CONFIGURATION_PATH`.

## Check and start

As an administrator, check the two files from their directory on the
trial host.

```sh
systemd-analyze verify ./depaper.socket ./depaper.service
```

Check for existing units with `systemctl cat depaper.service depaper.socket`
before installing either example. On a new host, place both files in
`/etc/systemd/system/` under their original names, owned by root with mode
0644. The service requires the socket. Enable the service at boot so
background work can begin before the first request.

```sh
systemctl daemon-reload
systemctl enable --now depaper.service
systemctl status depaper.socket depaper.service
curl --fail http://127.0.0.1:80/healthz
```

If the health check fails, check
`journalctl -u depaper.service -u depaper.socket`. A busy port, missing
configuration or missing writable directory can prevent startup.

For a backup or an update, stop **both** units together. Leaving the socket
active lets another request start the server again.

```sh
systemctl stop depaper.socket depaper.service
systemctl is-active depaper.socket depaper.service
```

Check that both say `inactive`. Stop any separate commands that write to
the archive. Make a [backup](../../docs/export.md#make-a-backup) before
changing program files. Keep the configuration and all data directories.
If you changed a unit, run the verification again and use
`systemctl daemon-reload`. Run `systemctl start depaper.service` and
repeat the status and health checks.

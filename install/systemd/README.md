# The Linux service

[The Linux guide](../../docs/linux.md) explains how to install, start and update
Depaper without containers. This page is about the two unit files that
`install.sh` puts into `/usr/local/lib/systemd/system`.

One [service](depaper.service) runs the web server, the imports, the folder
watcher and the regular jobs. paperless-ngx has four services for that. The
optional [socket](depaper.socket) opens [port 80](../../docs/linux.md#port-80).

## What the service may do

The service runs as the account `paperless`, without the rights of root.

- It can write only to `data`, `media`, `consume` and `.gnupg` of the
  installation. The last one is for [encrypted mail](../../docs/mail.md#encrypted-mail)
  and does not have to exist. The rest of the system is read-only for the
  service, also where file permissions would allow more.
- It has its own `/tmp` and `/var/tmp`. Both are empty after each stop.
- It does not see home directories.
- It cannot change the clock, kernel settings or the host name, and it cannot
  get more rights through another program.

`systemctl stop` waits up to five minutes until the server has ended. A document
whose import was interrupted is imported again after the next start. After a
crash, systemd starts the service again in five seconds. If it fails again, the
pause grows up to five minutes. So look at the log when the service does not
become active, for example after a mistake in the settings.

For a backup of the files, stop **both** units. A socket that stays active
starts the service again with the next request.

```sh
systemctl stop depaper.socket depaper.service
systemctl is-active depaper.socket depaper.service
```

Check that both say `inactive`, and stop other commands that write to the archive.

## Change the service

Do not edit the two files, because each update writes them again. Use
`systemctl edit depaper.service`. It makes a file in
`/etc/systemd/system/depaper.service.d`, which an update leaves alone.

**Another folder for documents, data, scans, logs, temporary files or the trash.** Name it
in `paperless.conf` and here. Otherwise the service cannot write there, and the
start ends with a message about the folder. For example, for documents on another
disk:

```ini
[Service]
ReadWritePaths=/mnt/archive/media
```

The service does not see folders below `/home`, and the log says that such a
folder does not exist. For example, for a scanner that writes to its own home
directory:

```ini
[Service]
ProtectHome=tmpfs
BindPaths=/home/scanner/inbox
```

**Another account.** The account must own `data`, `media` and `consume`. It must
be able to open the folder of the installation and to read `paperless.conf`.

```ini
[Service]
User=archive
Group=archive
```

**A database server on the same machine.** The service starts after
`postgresql.service` and `mariadb.service` if they exist. For a service with
another name, add `After=` with this name in the section `[Unit]`.

Run `systemctl restart depaper.service` after a change, and read the log.

## Install by hand

`install.sh` is the supported way. If you package Depaper yourself, keep these
rules:

- The folder with the program must have the name `program`, and `ptah`,
  `libpdfium.so` and `web/` must be beside `depaper`. Then the folder around it is
  the installation, with `paperless.conf`, `data`, `media` and `consume`. In
  another folder, the program uses the paths of the container under
  `/usr/src/paperless`.
- The program files belong to root, and the service account can only read them.
- Replace `program` as a whole. Files of another version in `web/` can break the
  interface.

# The container image

The image has everything that one installation needs: the server with its web interface, Ptah for the database, and the engines that read documents. It is made to take the place of the image of paperless-ngx v3.6.3 in an existing compose file: change the name of the image, and leave the volumes, the ports, the user and the settings as they are.

**No image is published yet** ([#63](https://github.com/stokaro/depaper/issues/63)), and much of paperless-ngx is missing. Do not use it for real documents. Make a backup before you try it with a copy of an existing installation, see [the takeover](decisions/takeover.md).

The first start takes over the data of an installation with SQLite or PostgreSQL. With MariaDB, that comes with [#67](https://github.com/stokaro/depaper/issues/67). Until then, Depaper stops with a message when it finds such data, and it changes nothing. A new installation can use all three.

## Build and start

```sh
docker build --file image/Dockerfile --tag depaper .
docker run --detach --name depaper --publish 8000:8000 \
    --env PAPERLESS_SECRET_KEY="$(openssl rand -hex 32)" \
    --env PAPERLESS_ADMIN_USER=admin --env PAPERLESS_ADMIN_PASSWORD="$PASSWORD" \
    --volume depaper-data:/usr/src/paperless/data \
    --volume depaper-media:/usr/src/paperless/media \
    depaper
```

Keep the secret key: sessions and API tokens for other programs depend on it. The build works for `linux/amd64` and `linux/arm64`, each on a machine of its kind. The image has 600 MB on amd64: 140 MB are Ptah, and 90 MB are the base system.

## What stays the same

| | |
| --- | --- |
| Volumes | `/usr/src/paperless/data`, `/usr/src/paperless/media`, `/usr/src/paperless/consume`, `/usr/src/paperless/export` |
| Working directory | `/usr/src/paperless/src` |
| Port | 8000, or the one in `PAPERLESS_PORT` or `GRANIAN_PORT` |
| User | `paperless` with the IDs 1000, or those in `USERMAP_UID` and `USERMAP_GID` |
| Tools for own scripts | `bash`, `curl`, `gosu`, Tesseract with English, German, French, Italian and Spanish |

## What is missing

- New documents come only through the [upload endpoint](imports.md) of the API. Files in the consumption folder stay there ([#106](https://github.com/stokaro/depaper/issues/106)), and the log has a warning if the folder has files. Mail comes with [#123](https://github.com/stokaro/depaper/issues/123).
- Depaper refuses office files, because it does not use Tika and Gotenberg yet ([#116](https://github.com/stokaro/depaper/issues/116)).
- Scripts in `/custom-cont-init.d` do not run yet ([#70](https://github.com/stokaro/depaper/issues/70)). The log has a warning if the folder has files.
- `PAPERLESS_OCR_LANGUAGES` installs no languages yet ([#70](https://github.com/stokaro/depaper/issues/70)). If `PAPERLESS_OCR_LANGUAGE` names a language that is not in the image, the server does not start. See [other languages](#other-languages) for the way until then.
- Many commands and settings have no effect yet, see [commands](commands.md) and [settings](settings.md#messages-at-the-start). The log of the start names the settings that you use.
- `gpg` is not in the image. It is under the GPL, and no function of Depaper needs it yet. The owner of the project can decide otherwise.

### Other languages

The image has the data for English, German, French, Italian and Spanish. Download the data of another language from [tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast), and mount the file. The name of the file is the name in `PAPERLESS_OCR_LANGUAGE`:

```yaml
services:
  webserver:
    environment:
      PAPERLESS_OCR_LANGUAGE: pol+eng
    volumes:
      - ./pol.traineddata:/usr/share/tesseract-ocr/5/tessdata/pol.traineddata:ro
```

Without the file, the container ends with a message that names all missing languages. With `restart: unless-stopped` in the compose file, Docker starts it again and again, after a while once in a minute, and the message is in the log each time. It ends before it changes the database, so the old container can go on with it.

## User and folders

The container starts as root and does these steps:

1. It waits up to 60 seconds for the server of the database, because Compose often starts both at the same time.
2. It does the [checks at the start](settings.md#checks-at-the-start) and looks at the data that it finds, and changes nothing. The start ends here if there is a mistake, for example if the old container still runs, if the database or the documents are missing, or if the takeover cannot work. The log has all mistakes of the settings, the folders and the programs at once. The database comes after them.
3. It creates the folders that are missing, and changes the owner of each file in the data, media, consumption, export and scratch folders that belongs to somebody else. It only looks at files that have the right owner, so this is quick in a large archive. If the owner cannot change, for example on a network share, the log has a warning. The start goes on if the server can write to the data, media and consumption folders all the same.
4. It gives up root for good and starts the server.

A command in place of the server also runs if step 2 fails, because it can be the way out. Step 3 is left out then.

Other people may be able to change some of the files that the start needs. So root uses only these:

| What | Who can change it | What the start does |
| --- | --- | --- |
| Programs and scripts of the image, `/etc/passwd`, `/etc/group` | root | It runs and writes them as root. |
| Environment of the container | whoever starts the container | It uses it as root. `USERMAP_UID` and `USERMAP_GID` work only here. |
| Files in `PAPERLESS_..._FILE` of the environment | their owner | Root reads them, so they can have the mode 0400. It follows a link on the way only if nobody else can have made it. |
| `paperless.conf` and the files that it names | possibly the server, or somebody with access to the folder | The user of the server reads them. If only root can read one of them, the start ends with a message. |
| Old data | the old container | The owner of the files reads it in step 2, but never root. |
| Data, media, consumption, export and scratch folders | the server, and everybody with access to a share | Root changes only owners in them, and never reads or runs a file. |
| `/usr/src/paperless/.gnupg` | the server | Root creates it and changes the owners in it, as in the folders above. |
| `/usr/src/paperless` and `/usr/src/paperless/src` | root | |
| Health check | whoever starts the container | Docker runs it as root every 30 seconds. It gives up root before it reads a file. |
| Command in place of the server, `docker exec` | whoever starts it | It runs as the user who calls it. The commands of Depaper give up root before they read `paperless.conf`. |

Root corrects the owners only in the folders that the environment names, and in the usual ones. If only `paperless.conf` names a folder, it must belong to the user of the server already, and a warning says so if it does not.

A link in the path of a folder could lead root to a file of somebody else. So root follows a link only if root owns it, and if it lies in a folder that belongs to root and that nobody else can write to. This holds for each part of the path. With another link, the owners stay as they are, and the log names the link. The server itself still follows it. If the link is right, write the folder that it leads to into the setting, or mount that folder instead. The start also refuses folders of the system, such as `/etc`.

The user of the server cannot write to its working directory `/usr/src/paperless/src`. An own script that runs as this user and writes a file there needs another folder, for example `../export`.

`USERMAP_UID=0` is possible, as in paperless-ngx v3.6.3, and the server runs as root then. This is right for a container runtime without root, where root of the container is an ordinary user of the host. In all other cases, whoever finds a mistake in the reading of documents controls the whole container. The log has a warning.

A container with `user:` in the compose file, or with `--user`, starts without root. The folders must belong to this user already. `USERMAP_UID` and `USERMAP_GID` have no effect there. `--cap-drop ALL` and `no-new-privileges` work with it.

A read-only root file system works with and without root. It needs a writable `/tmp`:

```yaml
services:
  webserver:
    read_only: true
    tmpfs: /tmp
```

If the data or the media folder is not mounted, Docker makes a volume without a name for it. A new container does not get this volume, so the log has a warning.

## Ports and health

The server listens on all addresses, for IPv4 and IPv6. `PAPERLESS_BIND_ADDR` or `GRANIAN_HOST` names one address. On a system without IPv6, it listens on IPv4 only.

Kubernetes writes an address such as `tcp://10.0.0.5:8000` into `PAPERLESS_PORT` if a service has the name `paperless`. Depaper ignores it. `GRANIAN_PORT` sets another port there.

The health check asks the server on the configured port, and the server asks its database. In paperless-ngx v3.6.3 the check always uses port 8000. The check does not read files as root. If `PAPERLESS_PORT_FILE` or `PAPERLESS_BIND_ADDR_FILE` names a file that only root can read, the server uses it, but the check asks at the usual address and calls the container unhealthy. So write the port and the address into `PAPERLESS_PORT` and `PAPERLESS_BIND_ADDR`, which are no secrets. A start that changes a large database can take longer than five checks, so failures count only after ten minutes or after the first success.

A stop takes less than ten seconds, also during an import. The next start begins this import again, see [imports](imports.md#a-stop-at-any-moment). The same holds after `docker kill` and after a power failure.

With a memory limit that is too low, Linux ends the process that reads a document. The server goes on, the task gets the status `failure`, and Depaper keeps the file. On a machine with 16 processors, a scan of twenty pages came through with a limit of 700 MB, and not with 350 MB. `PAPERLESS_THREADS_PER_WORKER` sets how many pages Depaper reads at once, which is one for each processor by default.

The server itself needs memory for the sign-in: 64 MiB for each check of a password, and at most 256 MiB for all checks at the same time. See [passwords](decisions/passwords.md#rules-that-come-with-it).

## Commands

The commands of paperless-ngx have their known names, in the short form and in the form `python3 manage.py`, and any user can call them:

```sh
docker compose exec webserver createsuperuser
docker compose exec webserver python3 manage.py document_index reindex
docker compose run --rm webserver manage_superuser
```

They run as the user of the container, in `/usr/src/paperless/src`, with the settings of the server. [commands.md](commands.md) has the list. Depaper does not have all of them yet. A missing one, such as `document_exporter`, prints the issue that brings it, and the exit code is not zero. So a backup script notices it.

`docker compose exec webserver depaper check` looks for mistakes in the installation and changes nothing. `docker compose run --rm webserver depaper check` does the same before the first start: it creates no folder and changes no owner. It does not report what the next start repairs, such as a missing folder or a wrong owner.

A command that is not from Depaper, such as `bash`, runs as the user of the container runtime, which is root by default.

## Parts and licenses

`/usr/share/licenses/depaper` in the image has the license texts of all parts, and `README.txt` there says which file is for which part. `ptah/modules.txt` has the texts of the Go modules in Ptah. Four of them are under the MPL-2.0 and one is so in part, and the file says how to get their source. The base is Debian 13. Three parts are not what Debian offers:

- **libtiff** comes from the source of Debian, without the support for JBIG. That needs JBIG-KIT, which is under the GPL. Only Tesseract loads this library. Depaper reads TIFF files itself and gives Tesseract another format.
- **qpdf** is built from its own source with its own cryptography, because the packages contain GnuTLS.
- **PDFium** is a build of [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) with a fixed checksum.

[The record about the engines](decisions/document-engines.md) has the reasons.

## Tests

`image/test/run.sh` tests a built image, also on another Docker host. It uploads the invented documents of [`crates/test-documents`](../crates/test-documents/README.md), which this command writes: `cargo run -p depaper-test-documents -- target/test-documents`. CI builds and tests the image on amd64 and arm64 for each pull request. It publishes nothing.

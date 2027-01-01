# Install Depaper with Docker Compose

Use an empty archive and invented documents. Depaper is in development.
For an existing archive, use the [migration guide](migration.md) on a copy
instead. The installer cannot upgrade an installation, see
[Update](administration.md#update).

Use a checkout of this repository, a terminal on Linux or macOS and a
Docker engine for Linux containers, version 28 or later. The build of the
image needs 30 GB of disk space. Use a recent Docker Compose with
support for `include` and `up --wait`. Run `docker context ls` and choose
the engine that will hold your archive. In the following commands, replace
`my-engine` with that context name.

## Guided installation

From the checkout, run

```sh
context=my-engine
sh install/install.sh "$context"
```

The installer proposes a new directory at `$HOME/depaper`. To choose
another location, give its path after the context name. Its parent must
exist. If the destination exists, the installer asks whether to create a
separate installation beside it. Answer **no** to leave everything alone.

Press Enter to accept a default. Check the summary before you answer
**yes** to install.

- **Address and port.** The default is `127.0.0.1:8000` on the Docker
  host. That is the other computer if you use a remote engine. Keep the
  loopback address while you try the archive. For access from elsewhere,
  set up [HTTPS and a reverse proxy](reverse-proxy.md).
- **Time zone and database.** The defaults are UTC and SQLite. You can
  choose PostgreSQL or MariaDB. Neither database exposes a port on the host.
- **Office files and OCR.** The image reads [office files](imports.md#office-files)
  itself. The installer enables them by default. Choose one OCR language
  or join several with `+`, for example `deu+eng`. Use the second column
  of [the list](../apps/depaper/src/languages.txt). The first start
  [downloads missing languages](image.md#other-languages).
- **Storage.** Docker volumes work with local and remote engines. With
  a local engine on a Unix socket you can choose four separate new
  subfolders for data, media, incoming files and exports. The server
  takes ownership of those folders. Keep your user and group IDs to
  read the exports and put scans into the incoming folder on Linux.
  When an ID is zero the installer suggests 1000.
- **Account.** Choose a name and an optional email address. After
  preparing the database, Depaper asks for the password twice in the
  terminal. The installer does not save it. The web port opens only
  after the administrator exists.

There is no published image yet. The installer uses a local image named
`depaper:local` or builds it from this checkout if absent. The first
build can take a long time. Set `DEPAPER_IMAGE` to choose another local
tag. The server uses that tag until you change it.

Open [the sign-in page](http://127.0.0.1:8000/) on the Docker host with
the default settings. Sign in, then [upload and find a scan](first-steps.md#upload-and-find-the-page).

## Manual installation

Build the image from the root of the checkout. Copy the Compose files
to their own new folder. Use a unique project name for each installation.
This example uses SQLite with office support.

```sh
context=my-engine
docker --context "$context" build --file image/Dockerfile --tag depaper:local .
mkdir -m 700 "$HOME/my-archive" &&
    cp -R install/parts "$HOME/my-archive/" &&
    cp install/sqlite-office.yaml "$HOME/my-archive/compose.yaml" &&
    cd "$HOME/my-archive" &&
    printf 'COMPOSE_PROJECT_NAME=my-archive\n' > .env &&
    docker --context "$context" compose up -d --wait
```

**Create the first account immediately.** Visit [the local server](http://127.0.0.1:8000/),
choose **Create the first account** and enter a name and password. Anyone
with access to the empty server can become its first administrator. Keep
the port private until you have signed in.

| Database | PDFs and scans | Also read office files |
| --- | --- | --- |
| SQLite | [sqlite.yaml](../install/sqlite.yaml) | [sqlite-office.yaml](../install/sqlite-office.yaml) |
| PostgreSQL 18 | [postgres.yaml](../install/postgres.yaml) | [postgres-office.yaml](../install/postgres-office.yaml) |
| MariaDB 12.3 | [mariadb.yaml](../install/mariadb.yaml) | [mariadb-office.yaml](../install/mariadb-office.yaml) |

Use the selected file as `compose.yaml` and keep [parts](../install/parts/)
beside it. The four mounts use the [standard paths](image.md#what-stays-the-same).
For a second installation, choose another directory, project name and
host port. Put the port in `.env` as `DEPAPER_PORT=8001`.

## Change a local approval

**A [Compose restart](https://docs.docker.com/reference/cli/docker/compose/restart/)
keeps the old environment.** A server can keep sending documents after
you remove an approval from the file. If delivery must stop immediately,
block access to the destination on every server and worker first. Leave
it blocked until you have checked each one. An update cannot recall
anything already sent.

Work in the installation directory. The supplied files read selected
values from `.env`, such as `DEPAPER_PORT`. Putting a new setting
there alone does not pass it to Depaper. Use `compose.override.yaml`
beside `compose.yaml`. Merge entries into the existing `webserver`
environment if you already have an override. The example below is for
a new trial. Keep existing settings you did not intend to change.

```yaml
services:
  webserver:
    environment:
      DEPAPER_ENABLE_CONSUME_SCRIPTS: "false"
      # DEPAPER_AI_LLM_APPROVAL: "<backend> <base address>"
```

This example keeps [import scripts](settings.md#import-scripts) off.
The commented line has no effect. Review [AI transfers](settings.md#ai)
or [external OCR](settings.md#external-ocr) before adding any approval.
For example, opening an inbox document can request model suggestions.
Use the exact value you reviewed, including spaces.

To withdraw permission for suggestions, remove `DEPAPER_AI_LLM_APPROVAL`
and its `_FILE` form from all [settings sources](settings.md#sources).
Check any mounted `paperless.conf` too. Removing an override can expose
a value from that file. Review the separate approval for the
[passage index](settings.md#index-document-passages) if you also want
to stop sending text for indexing.

With the installation running, plan a brief interruption. Check the context,
project, image and mounts privately. The merged configuration can show
secrets. Stop if anything else changed. Wait for active jobs to finish.
Use [Compose up](https://docs.docker.com/reference/cli/docker/compose/up/)
to replace the changed web container. Keep the database running.

```sh
docker --context "$context" compose config
docker --context "$context" compose up -d --wait --no-deps --pull never webserver
```

Check the **running container** as well. This example checks both
environment names after withdrawing permission for suggestions. It
prints no values.

```sh
docker --context "$context" compose exec -T webserver /usr/bin/dash -ec '
    if [ -n "${DEPAPER_AI_LLM_APPROVAL+x}${DEPAPER_AI_LLM_APPROVAL_FILE+x}" ]; then
        echo "A model approval setting is still present." >&2
        exit 1
    fi
    echo "Both names are absent from this container environment."
'
```

If the check fails, keep access blocked and review the sources again.
The command checks one container. It cannot check configuration files
or other processes. Repeat the check for each approval you removed,
changing both names. Verify that the archive opens before resuming work.

## Keep the archive

Practice [restoring the default volumes](restore.md) before you need to recover a document. The guide covers SQLite and PostgreSQL 18 and shows how to move between them with an export.

Keep the installation directory and its `.env` file. The project name
selects the volumes. The short-lived `keys` service creates the application
key and any database passwords from random bytes in separate volumes.
It reuses the same files at the next start. Back up these volumes too.
A lost [secret key](settings.md#sign-in) can make stored credentials
unreadable. Never use `down -v` on an archive you want to keep.

Run these commands from the installation directory with the same Docker
context. A completed `keys` service with exit code zero is normal.

```sh
docker --context "$context" compose ps -a
docker --context "$context" compose logs --tail 30 webserver
docker --context "$context" compose stop
docker --context "$context" compose up -d --wait
```

If you stopped at the first password prompt, stay in the installation
directory. Run `docker --context "$context" compose run --rm webserver createsuperuser`
and then the last command above. If you have already signed in, see
[account recovery](settings.md#first-administrator).

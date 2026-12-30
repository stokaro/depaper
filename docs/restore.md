# Restore an installation on another Docker engine

Try this on invented documents before you need it. Start with the [Compose installer](install.md) and its default named volumes. These steps cover SQLite and the supplied PostgreSQL 18 service. They assume a trusted backup, a private computer running the Docker CLI and exclusive use of the destination project.

| What you need | What to keep |
| --- | --- |
| The same installation, including API tokens and queued work | A [stopped copy](#save-the-stopped-installation) of the database, data, media and keys from the same point in time |
| Documents, accounts and rights on another database system | A [full export](#move-from-sqlite-to-postgresql) and new API tokens after import |
| A way back to paperless-ngx | The [original installation and backup](migration.md#go-back-to-paperless-ngx) from before the switch |

An export [omits some records](export.md#what-is-not-in-it). Neither method replaces a backup of your installation directory, including `.env`, the Compose files, startup scripts, settings and secrets stored elsewhere. Keep pending scans and older exports separately. Never edit or move files in the media folder by hand.

## Before you start

1. Record the image versions, document count, a search term, the owners and readers of a few documents and the checksums of their originals. Include one document a reader can open and one they cannot. Run the [file check](file-check.md) and investigate any problems.
2. Keep the backup on private encrypted storage, away from the original machine. Allow space for all volumes and a separate working copy. A copy can contain readable documents, password hashes and working credentials.
3. Use a fresh shell with no installation settings exported. In the **source installation directory**, replace both context names below. Use the same shell when you change directories. The examples use Bash, `shasum` and `cmp`. Stop on any error. Keep the previous backup until you have tested the new one.

```sh
source_engine=my-source
target_engine=my-trial
source_stack() { docker --context "$source_engine" compose "$@"; }
source_stack ps -a
source_stack config
source_stack exec -T webserver document_sanity_checker --fail-on-errors
```

Read the configuration privately. It can contain secrets. Stop here for custom mounts, external volumes, a separate database server or a different layout. Those need their own backup plan. In particular, changing the project name leaves bind mounts pointing at the same files.

For either route, stop the writers first. To keep the same database system, save and restore the stopped copy. To switch database systems, prepare an isolated PostgreSQL destination and use the [SQLite export procedure](#move-from-sqlite-to-postgresql). A stopped copy is also a useful fallback before a switch.

## Save the stopped installation

Pause uploads, scanners, scheduled exports and other writers. Let tasks finish. Stop all replicas. Copying the media first on a running installation can leave a newly imported document in the database without its file. A deletion can also make two live copies disagree.

```sh
source_stack stop -t 60
source_stack ps -a
```

Check that all services stopped cleanly, including PostgreSQL if present. Resolve a forced stop before continuing. Use the same PostgreSQL image and platform when restoring a [complete database cluster](https://www.postgresql.org/docs/18/backup-file.html). To change systems, use an export.

If you need only the export, leave the source stopped and skip to [the destination setup](#prepare-an-isolated-destination).

The following commands use a new directory under your home folder. Change that path to private backup storage and set `system` to `sqlite` or `postgres`.

[Docker copies](https://docs.docker.com/reference/cli/docker/container/cp/) the contents of each mount from a stopped container to the computer running the CLI. Keep the files together. The key service holds the application key and, for PostgreSQL, the database password.

```sh
system=sqlite
umask 077
backup=$(mktemp -d "$HOME/archive-backup.XXXXXXXX")
printf 'Backup directory %s\n' "$backup"
(
    set -eu
    test -d "$backup" && test -n "$backup" || exit 1
    services=$(source_stack config --services)
    case "$system" in
        sqlite) ! printf '%s\n' "$services" | grep -qx database || exit 1 ;;
        postgres) source_stack config --images | grep -qx 'postgres:18' ;;
        *) exit 1 ;;
    esac
    web=$(source_stack ps -aq webserver)
    keys=$(source_stack ps -aq keys)
    test -n "$web" && test -n "$keys" || exit 1
    running=$(source_stack ps -q --status running)
    test -z "$running"
    set -C
    save_mount() { docker --context "$source_engine" cp -a "$1/." - > "$backup/$2.tar"; }
    save_mount "$keys:/new/key" key
    save_mount "$web:/usr/src/paperless/data" data
    save_mount "$web:/usr/src/paperless/media" media
    if test "$system" = postgres; then
        db=$(source_stack ps -aq database)
        test -n "$db"
        save_mount "$keys:/new/password" password
        save_mount "$db:/var/lib/postgresql" database
    fi
    printf '%s\n' "$system" > "$backup/system"
    cd "$backup"
    set -- system key.tar data.tar media.tar
    if test "$system" = postgres; then set -- "$@" password.tar database.tar; fi
    shasum -a 256 "$@" > sums
)
```

A failed copy is incomplete. Keep it separate and retry in a fresh directory. If this is a rehearsal, restart the original with `source_stack up -d --wait` and resume its writers after the copy. For a permanent move, keep it stopped until you have chosen which installation to use.

## Prepare an isolated destination

Use a separate machine with the same images available. Work in a new directory with a copy of `compose.yaml` and `parts/` for the chosen system. Keep the source configuration as a reference.

Use a clean `.env` with a different project name, an unused loopback port and the appropriate image, time zone and user IDs. Leave the volume settings at their defaults. Keep the consumption folder empty.

Leave [service approvals](install.md#change-a-local-approval) for AI and external OCR out of the trial, including their `_FILE` settings. Keep import scripts off. Review the destinations again before enabling them on a replacement server.

Keep the original OCR languages with a cold copy. For a fresh import, choose a [bundled language](image.md#other-languages) until you have supplied the other languages offline.

**Keep the trial offline.** Block outbound access before starting services. A cold copy can resume pending tasks, including [mail with attachments](workflows.md#send-mail). Leave SMTP, external sign-in, scanners, startup scripts and proxies disconnected. Start with a local administrator. For the supplied files, put this in a new `compose.override.yaml` in the trial directory.

```yaml
networks:
  default:
    internal: true
services:
  webserver:
    environment:
      PAPERLESS_EMAIL_TASK_CRON: disable
      PAPERLESS_EMPTY_TRASH_TASK_CRON: disable
      PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON: disable
```

Inspect the effective configuration before creating anything. Check the image, the isolated network, the web address and each mount. With PostgreSQL, the database host must be the trial service `database`. Use the Docker host for the local web checks. Keep the firewall in place even if the internal network limits browser access.

```sh
trial=archive-rehearsal
trial_stack() { docker --context "$target_engine" compose -p "$trial" "$@"; }
trial_stack config
trial_stack ps -a
docker --context "$target_engine" volume ls --filter "name=${trial}_"
create_trial() (
    set -eu
    existing=$(trial_stack ps -aq)
    volumes=$(docker --context "$target_engine" volume ls -q --filter "name=${trial}_")
    if test -n "$existing$volumes"; then
        echo 'Choose an unused project name.' >&2
        exit 1
    fi
    trial_stack create --pull never
)
```

If any container or volume already exists for this project, choose another name and check again. Use a separate fresh project for each restore, including retries. Choose **one** of the following procedures.

## Restore the stopped copy

Use the same database system as the source. If you also made an export, set `backup` back to the directory of the stopped copy. Keep the services stopped until all the files are in place. The command `create` prepares empty containers and volumes without starting the key service or initializing a database.

```sh
(
    set -eu
    test -n "$backup" && test -d "$backup" || exit 1
    system=$(cat "$backup/system")
    (
        cd "$backup"
        set -- system key.tar data.tar media.tar
        if test "$system" = postgres; then set -- "$@" password.tar database.tar; fi
        actual=$(shasum -a 256 "$@")
        printf '%s\n' "$actual" | cmp sums -
    )
    services=$(trial_stack config --services)
    case "$system" in
        sqlite) ! printf '%s\n' "$services" | grep -qx database || exit 1 ;;
        postgres) trial_stack config --images | grep -qx 'postgres:18' ;;
        *) exit 1 ;;
    esac
    create_trial
    web=$(trial_stack ps -aq webserver)
    keys=$(trial_stack ps -aq keys)
    test -n "$web" && test -n "$keys" || exit 1
    restore_mount() { docker --context "$target_engine" cp -a - "$1" < "$backup/$2.tar"; }
    restore_mount "$keys:/new/key" key
    restore_mount "$web:/usr/src/paperless/data" data
    restore_mount "$web:/usr/src/paperless/media" media
    if test "$system" = postgres; then
        db=$(trial_stack ps -aq database)
        test -n "$db"
        restore_mount "$keys:/new/password" password
        restore_mount "$db:/var/lib/postgresql" database
    fi
)
```

Checksums detect accidental damage. They cannot establish who made the backup. Stop if anything failed. Continue with [the checks](#check-the-restored-archive).

## Move from SQLite to PostgreSQL

Return to the SQLite source directory. Use a full export from a one-off container with the original web service **stopped**. Leave other writers paused and scheduled jobs off. The export only includes changes made before it started. If the source changes before the switch, repeat the export with a new name and import it into another empty project.

Choose a new name in a private, dedicated export volume. Check that `restore.test.zip` is unused or replace that name throughout. This example uses a plain ZIP with invented data. [Protect credentials](export.md#protect-credentials) when saving sensitive settings. A passphrase still leaves the documents readable.

```sh
# In the source installation directory
umask 077
backup=$(mktemp -d "$HOME/archive-move.XXXXXXXX")
(
    set -eu
    test -d "$backup" && test -n "$backup" || exit 1
    running=$(source_stack ps -q --status running)
    test -z "$running"
    services=$(source_stack config --services)
    ! printf '%s\n' "$services" | grep -qx database || exit 1
    source_stack run --rm -T --pull never webserver document_exporter ../export -z -zn restore.test
    web=$(source_stack ps -aq webserver)
    test -n "$web"
    docker --context "$source_engine" cp "$web:/usr/src/paperless/export/restore.test.zip" "$backup/"
)
```

Return to the destination directory. Use the [PostgreSQL Compose file](../install/postgres.yaml) for a fresh [isolated destination](#prepare-an-isolated-destination). The importer needs an empty archive. Leave the web service stopped and let the database and keys start for the import.

```sh
# In the empty destination project
(
    set -eu
    test -s "$backup/restore.test.zip"
    trial_stack config --images | grep -qx 'postgres:18'
    create_trial
    web=$(trial_stack ps -aq webserver)
    test -n "$web"
    docker --context "$target_engine" cp "$backup/restore.test.zip" "$web:/usr/src/paperless/export/restore.test.zip"
    trial_stack run --rm -T --pull never webserver document_importer ../export/restore.test.zip
)
```

For a protected export, mount the passphrase file privately and use the [matching import option](export.md#restore-a-backup-with-a-passphrase). If the importer fails, keep the source and backup. Start again with empty volumes.

## Check the restored archive

```sh
trial_stack up -d --wait
trial_stack exec -T webserver document_sanity_checker --fail-on-errors
```

- Read the report, including warnings. Check the count, search after indexing, download the originals and compare the bytes. Check both reader cases. A successful file check alone cannot prove that the correct people have access.
- On a stopped copy the original API tokens still work. After an export and import, sign in again and issue new tokens to clients. Review public links, scheduled rules and mail accounts before reconnecting anything. An export leaves out mail history. A rule could fetch messages again.
- If checks fail, keep both copies isolated. Return to the untouched source before accepting new changes. Once the new installation accepts writes, switching back can lose those changes. Keep only one installation connected to scanners, mail and clients.

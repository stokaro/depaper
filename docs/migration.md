# From paperless-ngx to Depaper

Depaper can take over SQLite, PostgreSQL 14 or later, and MariaDB 10.11 or later. There is no release yet. Try this procedure with a copy of your archive before you consider switching real data.

- Check [who can read each copy](security.md#which-copies-need-protection), including the old tables and the settings of the trial.
- Use one backup of the database, data, and media from the same moment. Stop every writer before copying volumes.
- Give the trial a separate, empty consumption folder. Depaper imports files in that folder on startup and removes them after a successful import.
- Finish both passes of a scan and check every part of a split scan before the switch. Keep a separate copy of the input. [Test the scanner](#check-scanner-jobs) with invented pages before reconnecting it.
- Pause scheduled exports. Give the trial a new, empty backup directory that only the trial server can write to. [Review the export command](#check-backup-jobs) before using it again.
- Set `PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON=disable` in the Depaper trial. A database takeover keeps enabled schedules. [Review reminders](#workflows) before allowing the first run.
- Set `PAPERLESS_EMAIL_TASK_CRON=disable` in the trial. Skip manual fetching and [connection tests on copied mail accounts](#check-mail-accounts). Leave the live Gmail and Outlook application credentials and their `_FILE` settings out of the trial configuration. Keep the original secret files intact.
- Leave [local approvals](install.md#change-a-local-approval) for model services and external OCR out of the trial. Check the service environment, secret file settings and any mounted configuration before starting the copy. Keep import scripts off.
- Remove live SMTP credentials from the trial. Use a test mail server with no external delivery. Disabling scheduled fetching still lets the application send mail.
- Set `PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES=` before starting a trial copy. The empty value blocks even [previously approved requests](#workflows) that are waiting for delivery. Blocked requests will not retry.
- Set `PAPERLESS_EMPTY_TRASH_TASK_CRON=disable` in the trial to keep entries past `PAPERLESS_EMPTY_TRASH_DELAY`, which defaults to 30 days. Without this setting the scheduled job removes the entries. Files still named by the old archive stay on disk.
- Keep the old image, settings, and database for [rollback](#go-back-to-paperless-ngx). Also keep the backup. A Depaper export cannot be imported into paperless-ngx.

This block has the settings for a trial with Compose. Put them into the trial file, and remove what the original file says about SMTP, mail providers, model services and external OCR.

```yaml
services:
  webserver:
    environment:
      PAPERLESS_URL: http://localhost:8010   # the address that you open in the trial
      PAPERLESS_EMAIL_TASK_CRON: disable
      PAPERLESS_EMPTY_TRASH_TASK_CRON: disable
      PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON: disable
      PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES: ""
```

For an installation made with Depaper's Compose files, [rehearse a restore](restore.md) with both the application key and the database credentials. A copy can resume pending work, including [mail with attachments](workflows.md#send-mail). Keep the trial offline.

[The record about the takeover](decisions/takeover.md) explains what Depaper does with an old database and how the way back works.

If you use an identity provider, [check local administrator access](#check-sign-in-through-a-provider) before the trial. A sign-in through the provider can remove the last administrator's rights.

## Versions

Depaper supports databases of paperless-ngx **v3.6.0 to v3.6.3**. It checks the database changes, so it can also accept a newer release that has exactly the same schema and migration history. An unknown database change stops the takeover before Depaper writes anything. Check the [supported versions](decisions/reference-versions.md) before upgrading.

### Older: version 3 before v3.6.0

> ... is from paperless-ngx v3.1: its last change is ...

1. Back up the stopped installation before upgrading. Set the image of the web server to `ghcr.io/paperless-ngx/paperless-ngx:3.6.3` and start it.
2. Wait until the container is healthy. It has brought the database up to date then.
3. Look at a few documents, and stop the container.
4. Follow [Before you begin](#before-you-begin) with the upgraded archive, then switch to Depaper.

### Older: version 2

> ... is from paperless-ngx v2.20.15 or a version shortly before it: its last change is ...

> ... is from a version of paperless-ngx before v2.20.15: its last change is ...

Version 3 of paperless-ngx accepts only the database of v2.20.15.

1. Back up the stopped installation before changing any files. If some of your documents are encrypted by a very old version, decrypt them with your version of paperless-ngx. Version 3 cannot do it anymore.
2. Set the image to `ghcr.io/paperless-ngx/paperless-ngx:2.20.15` and start it. Wait until the container is healthy, and stop it. Leave this step out if you use this version already.
3. Read [what changes in version 3](https://docs.paperless-ngx.com/migration-v3/), because some settings have new names.
4. Go on with the steps for version 3 above. The first start of v3.6.3 reads all your files, which can take long.

For Paperless, Paperless-ng, or a LinuxServer.io image, first move the archive to the standard paperless-ngx distribution. Keep a backup at each step. Use v2.20.15 as the bridge to v3.6.3 if the old database has not reached that version. Complete and check the upgrade before you follow the Depaper switch.

### Newer than v3.6.3

> ... is from a version of paperless-ngx that this version of Depaper does not know: it has the change ...

paperless-ngx cannot bring a database back to an older version. So there are two ways:

- Continue with your version of paperless-ngx until a release of Depaper names it.
- If you updated a short time ago, restore the copy of the volumes from before the update: the database, the data folder and the media folder of the same moment. Everything that came later is missing then.

### Incomplete

> ... is incomplete: ... is missing

An update of paperless-ngx was interrupted, or somebody changed the tables. Start paperless-ngx v3.6.3 once, and then Depaper. If the message stays, restore a backup.

## Before you begin

1. Pause incoming mail and stop sending files to the consumption folder. Wait for the list of tasks to show no running or waiting work. Put files you want to keep out of the consumption folder.
2. Record the document count as an administrator. Choose a search term and a few documents whose originals and archived files you can check later. Save the original Compose file, environment files, secret, and exact image tag. Protect them like the backup.
3. Stop the whole Compose project with `docker compose stop`. Stop any other process that can write to the same database or folders. Copy the stopped database volume or SQLite file, data volume, and media volume together. For an external database, stop application writers and use a consistent backup made with that database server's tools.
4. Restore the backup to separate volumes or directories and, for a database server, a separate database with its own trial credentials. Copy the Compose file to `compose.trial.yaml`. Use a separate Compose project and a free host port. Keep the destinations inside the containers the same, and change every bind mount or external volume source for data, media, and consumption to the trial copy. Inspect the resolved mounts and database destination with `docker compose -f compose.trial.yaml -p depaper-trial config`. Its output may contain secrets. A [setting read from a file](settings.md#secret-files) overrides the value in Compose. Check the files behind `PAPERLESS_DBHOST_FILE`, `PAPERLESS_DBNAME_FILE`, and the other database and mail settings. Replace live connection details and credentials with trial values before startup. Isolate the consumption folder and disable scheduled mail fetching and trash cleanup in the trial configuration before starting either application. Check that the old application can open the restored archive and download the selected originals. Stop that instance before pointing Depaper at its data.
   If `PAPERLESS_URL` or `PAPERLESS_ALLOWED_HOSTS` still has the real address, the trial answers other addresses with the status 400. So set them to the address of the trial.
5. Check space on the machine that stores the data and on the database server. SQLite creates `depaper.sqlite3` beside `db.sqlite3`. PostgreSQL and MariaDB add tables in the same database. Allow roughly twice the size of the old database for the new data, plus room for the backup, new index, and temporary import files. Depaper checks SQLite space before writing. On a database server, check space yourself. [Measured sizes](decisions/takeover.md#measurement) can help with planning.

### Copy named volumes

Compose puts the name of the project before the name of a volume. `docker volume ls` shows the names. These commands copy the volumes of the stopped project `paperless` for the project `depaper-trial`:

```sh
copy() {
    if docker volume inspect "$2" >/dev/null 2>&1; then echo "$2 exists already" >&2; return 1; fi
    docker volume create "$2" &&
        docker run --rm --volume "$1:/from:ro" --volume "$2:/to" debian:13-slim cp -a /from/. /to/
}
copy paperless_data depaper-trial_data
copy paperless_media depaper-trial_media
copy paperless_pgdata depaper-trial_pgdata   # for a database server in the same project
```

Compose warns that it has not created these volumes. That is right here. The same function makes the backup:

```sh
copy paperless_data before-depaper_data
copy paperless_media before-depaper_media
copy paperless_pgdata before-depaper_pgdata
```

To use the backup later, copy it again, from `before-depaper_data` to `paperless-again_data` and so on, and start the original Compose file with `-p paperless-again`. The backup itself stays as it is then. Give the volume for the consumption folder no copy, so that it begins empty.

**A copied database keeps its old password.** A new `POSTGRES_PASSWORD` or `MARIADB_PASSWORD` in the Compose file counts only for an empty volume. Start the database alone and change the password there. Then start the application with the same one in `PAPERLESS_DBPASS`.

```sh
docker compose -f compose.trial.yaml -p depaper-trial up -d db
# PostgreSQL
docker compose -f compose.trial.yaml -p depaper-trial exec db \
    psql --username paperless --dbname paperless --command "ALTER USER paperless PASSWORD '<trial password>'"
# MariaDB
docker compose -f compose.trial.yaml -p depaper-trial exec db \
    mariadb --user root --password --execute "ALTER USER 'paperless'@'%' IDENTIFIED BY '<trial password>'"
```

### Build the image

There is no published image yet. Build one from the Depaper revision that you want to try, in a checkout of this repository. The commands in this guide use the name `depaper:trial`. If your scripts need it, [build the Debian image](image.md#the-image-on-debian) from it.

```sh
docker build --file image/Dockerfile --tag depaper:trial .
```

### Check mail accounts

**A copy still has access to your real mailboxes.** A fetch can delete, move or mark messages before the original installation sees them. Set `PAPERLESS_EMAIL_TASK_CRON=disable` before startup. The log of a start must not have a line that begins with `the server fetches the mails of`. If it has one, stop the trial at once: the schedule is on. Leave `mail_fetcher` off. It checks all accounts.

Even a [connection test](mail.md#the-test-of-an-account) with saved credentials can renew expired access. If the provider replaces a refresh token, only the copy gets the replacement. Changing the email address on an existing account can still use its stored credentials.

- **For a trial**, add a separate mail account with a test mailbox and a rule of its own. Use a mail server isolated from external delivery. [Fetch only that account](mail.md#when-the-mails-come). For a provider sign-in test, use a separate empty installation with a test application, its own secret files and a registered test return address.
- **For the switch**, stop the old service first. Keep its [provider registrations](settings.md#gmail-and-outlook) and configure the matching credentials on the new server. Check the return address, including any installation prefix. Test the saved account before resuming the schedule. A working refresh token lets the account [continue without a new sign-in](mail.md#connect-gmail-or-outlook).
- **If you switch back**, stop Depaper first. The old database has none of the tokens renewed in Depaper. Test access in the old installation and authorize it again if needed before resuming mail processing.

If you use [encrypted mail](mail.md#encrypted-mail), review
`PAPERLESS_ENABLE_GPG_DECRYPTOR` and `PAPERLESS_EMAIL_GNUPG_HOME`
before the first fetch. Depaper honors the switch, but its image does
not include GnuPG. Keep the production key directory and agent socket
out of a trial. To test decryption, install GnuPG separately and use a
test key and a new mailbox. Verify the document owner, the readable
attachment or message and the mailbox action before enabling live
fetches. A failed decryption leaves the message for the next fetch.

### Test startup scripts

If you use `/custom-cont-init.d`, review the scripts before starting the trial. A script runs with the container user's rights and can read its settings. Use a copy of the scripts, separate test credentials and an empty archive for the [first test](image.md#own-scripts). The commands there call the image `depaper`, so write `depaper:trial` in its place. Then start the trial with the backup copy. Check the log and verify each script's result, even if the server started. A warning does not stop the script, and a failed script need not stop the server. Scripts run in `/usr/src/paperless/src`, so use absolute paths in them.

The default image runs `bash` scripts with OSH. In particular, `exec > >(tee file)` can prevent startup. The last part of a pipeline can change the current directory or end the script. An exit trap inside a subshell can be skipped. Variables such as `BASH_COMMAND` and `EPOCHSECONDS` can be empty, and some forms of `sed` change the text differently. Check the [full list and replacements](image.md#own-scripts). Build [the Debian image](image.md#the-image-on-debian) if you need Bash, Debian tools such as `apt-get`, or scripts that you cannot adapt and retest.

### Review import scripts

Depaper retains `PAPERLESS_PRE_CONSUME_SCRIPT` and
`PAPERLESS_POST_CONSUME_SCRIPT` but leaves both programs off. The startup
log warns about the saved paths. Review the executables, interpreters,
file permissions and external destinations before enabling them with
`DEPAPER_ENABLE_CONSUME_SCRIPTS=true` on each worker. Test with invented
files and a local destination first. The programs have the server user's
rights, including network access.

Check these differences before switching over.

- The environment starts with `PATH`, `TZ` and `PAPERLESS_URL` when
  available, a private `TMPDIR` and the [import variables](imports.md#import-scripts).
  List additional nonsecret names in `DEPAPER_CONSUME_SCRIPT_ENV`.
  Depaper ignores reserved names and warns about them.
- All paths point to copies and expire when the script ends. A script
  that queues work for later should pass a document ID and use the API.
  Allow scratch space for two copies before processing and for the
  original, archive file and thumbnail afterward.
- If a script changes the input, the task keeps the original bytes
  separately. A failure after saving names the new document. Check the
  task result before retrying. Finish pending imports before downgrading.

### Stop the old service

Never run paperless-ngx and Depaper at the same time on the same data. Each start and each command of Depaper stops if it notices that the old container runs. Only `depaper old-database report` and `ignore` work then too, because they do not touch its data. It looks for a lock on `celerybeat-schedule.db` in the data folder, which the scheduler of paperless-ngx v3.6.3 keeps open the whole time, and on `db.sqlite3`. So it does not notice the old container in these cases:

- It runs on another computer, or the file system of the data folder has no locks, as some network shares.
- It has another data folder than Depaper, also if both use the same database server or media folder.
- The file is not there, because somebody deleted it while the old container ran, or because the old container keeps its schedule in another place.
- It starts after Depaper. The server of Depaper does not look again while it runs.

On each host that can reach the archive, check the running containers
on each Docker engine. Check standalone services and scheduled jobs
separately. A stopped container alone cannot confirm that all writers
have stopped.

**A document that you remove for good keeps its files.** The old tables still name them, and paperless-ngx would miss them after a way back. So the document is gone from Depaper, but its files stay in the media folder until the old data is gone. The same happens to documents that have been in the trash for 30 days. `depaper old-database report` lists these files. After you have removed the old tables or the old database file, the next start of Depaper deletes them. If a document must be gone at once, delete the files in this list by hand, and remember that the old database and your backups have its text too. [The trash](trash.md#beside-an-old-installation) has the details.

Do not change other files in the media folder by hand after the takeover. Depaper cannot tell your new file from one of another program, and does not show it. Upload it as a new document. You can move or copy the whole folder.

## Switch the Compose service

Use the image from [Build the image](#build-the-image). In the trial Compose file, change the image of the application service, called `webserver` below. These snippets show the relevant settings. Keep the trial mounts, port mappings, and dependencies from the backup check. Use the trial database host, name, and credentials. Keep `PAPERLESS_SECRET_KEY` and any `_FILE` mount that provides it. During a real switch, use the same procedure with the original database settings and mounts, after stopping the old installation and taking a new backup.

**SQLite.** Keep the data and media mounts and the SQLite setting if you already set it. Without a database host, Depaper uses SQLite by default. Leave `db.sqlite3` where it is.

```yaml
services:
  webserver:
    image: depaper:trial
    environment:
      PAPERLESS_DBENGINE: sqlite
```

**PostgreSQL.** Keep the existing host, port if set, database name, user and password or password file. Keep TLS settings and mount the certificate files at the same paths.

```yaml
services:
  webserver:
    image: depaper:trial
    environment:
      PAPERLESS_DBENGINE: postgresql
      PAPERLESS_DBHOST: db
      PAPERLESS_DBNAME: paperless
```

**MariaDB.** Keep the existing connection settings as for PostgreSQL, with the MariaDB options in [Database settings](settings.md#database). Review the [MariaDB checks](#mariadb) before starting.

```yaml
services:
  webserver:
    image: depaper:trial
    environment:
      PAPERLESS_DBENGINE: mariadb
      PAPERLESS_DBHOST: db
      PAPERLESS_DBNAME: paperless
```

Start the service and follow its log.

```sh
docker compose -f compose.trial.yaml -p depaper-trial up -d webserver
docker compose -f compose.trial.yaml -p depaper-trial logs -f webserver
```

On the first takeover, look for `the database schema is ready`, then `taking the data over from` with the location of the old database. The line `listening on` gives the HTTP address once the server accepts connections. Check that the log names the intended database system and paths. Look for messages about the takeover, missing originals, changed names, settings with no effect, and workflows with actions left out. Finish the trial checks before directing users or import sources to Depaper.

With a database server in the same Compose project, the log usually warns that the connection is not encrypted. paperless-ngx connects in the same way and does not say it. [Database settings](settings.md#database) has the option that turns encryption off on purpose, and with it the warning.

With `restart: unless-stopped`, a container that cannot start repeats its message again and again. Stop it with `docker compose -f compose.trial.yaml -p depaper-trial stop webserver` before you correct the cause.

| If the first start stops | What to check |
| --- | --- |
| Unsupported version or incomplete schema | Follow the [version instructions](#versions). |
| Another program has the data open | Stop the old application on every computer. |
| The old database has documents but none of the originals can be found | Check the media volume and `PAPERLESS_MEDIA_ROOT`. Restore missing files from the same backup as the database. |
| Files are present without a matching database | Restore the correct database and data mounts. Start a new archive only with a separate empty database and empty directories. |
| The old database disappeared during a takeover | Restore access to the same old database and start Depaper again. |
| An empty Depaper archive already exists beside the old database | Choose the archive with the [old database commands](#old-database-commands). If Depaper already has documents, it warns and continues with them. |
| One or more objects have a missing owner | Use a superuser in the old application to assign the objects named in the message to valid owners. Follow the recovery instructions in the log for items in the trash. If Depaper needs an active superuser for orphaned records, restore or create one in the old archive first. |
| A value in the old database cannot be read | Use the table, row and column in the message to locate the invalid value. Correct it in the old installation or restore a known good backup. |
| The new SQLite database will not fit, or a MariaDB text is too large | Free space or extend the disk before retrying. For MariaDB, follow the suggested `max_allowed_packet` setting. |
| A path is empty or a required `_FILE` target is missing | Restore the correct path or mount. An empty `PAPERLESS_DATA_DIR` or `PAPERLESS_MEDIA_ROOT` stops Depaper. See [settings from files](settings.md#secret-files) for when a missing file causes a warning. |

See [checks at the start](settings.md#checks-at-the-start) for configuration, folder, and engine failures. After a takeover is interrupted, correct the cause and start Depaper again with the same data. The old database remains available.

### MariaDB

Depaper takes over a database in MariaDB, and goes on in the same one. The old tables stay as they are.

1. **Look at the version of the server.** `SELECT VERSION();` shows it. Depaper needs [MariaDB 10.11 or later](decisions/database.md#decision). It refuses MySQL and older versions of MariaDB, and nothing changes then. So update an older server first, and check that paperless-ngx works with it. `SELECT @@GLOBAL.sql_mode;` must not have `ANSI_QUOTES` or `NO_BACKSLASH_ESCAPES`: the server does not have them by default, and Depaper cannot make its tables with them. Take them out for the time with Depaper.
2. **Look at the free space of the server.** Depaper cannot see it. In [our measurement](decisions/takeover.md#measurement), the new tables had 1.7 times the size of the old ones.
3. **Do the steps under [Before you begin](#before-you-begin).** The copy of the database volume belongs to them.
4. **Change the image of paperless-ngx to Depaper.** Keep `PAPERLESS_DBENGINE=mariadb`, the other settings of the database, and `PAPERLESS_SECRET_KEY`.
5. **Start, and read the log.** If a long text stops the start, nothing has changed. Depaper needs about twice the size of the text of a document or of a custom field at once, and the setting `max_allowed_packet` of the server limits that. With the default of 16 MiB, this is a text of about 8 MB. The message names the documents, the fields and a value that is large enough. In a compose file, `command: --max-allowed-packet=64M` at the MariaDB service sets it. Start the server again and then Depaper.
6. **Look for new names in the log.** Two objects can have one name in paperless-ngx, for example after you deleted a user who had a tag with the name of another one. Depaper gives the second one its number, for example `Same (11)`, and the log has the old and the new name. Give it another name, or delete it, if you do not need it. If a file name has the name of such an object, the file stays where it is. It gets the new name when its document changes, or with the command [`document_renamer`](file-names.md#all-documents-at-once).

You need no tables for time zones, and you do not have to run `convert_mariadb_uuid`. If a start was interrupted, start again: Depaper begins the takeover again from the old tables.

## Check the archive

1. Sign in again as an administrator. All users need a new session after the switch, and again if `PAPERLESS_SECRET_KEY` changes.
2. Compare the document count with the one recorded before the switch. Search for a known term after the log reports that the new search index is complete. Open a few documents and check their tags, links and access with an account that should have limited rights.
3. Download the same originals and archived files you checked before the switch. Compare the bytes or their checksums with the backup. Review missing-file warnings even when the service starts successfully.
4. Run `docker compose -f compose.trial.yaml -p depaper-trial exec webserver depaper check` to check the installation. Then run `docker compose -f compose.trial.yaml -p depaper-trial exec webserver document_sanity_checker --fail-on-errors`. The [file check](file-check.md) compares stored files with the database and reports damage without changing the files. Review any problems before switching.
5. Upload a test document. Wait for the import result and confirm you can find and download it. If you also test the consumption folder, give it a disposable copy.

### What is built again, and what is lost

Depaper builds its own [search index](search.md#a-new-index) in the data folder and trains its [classifier](automatic-matching.md) after indexing. Large archives can need time before search and automatic matching give their full results. Depaper does not import an existing AI index. [Building a new passage index](settings.md#index-document-passages) can send the entire active archive to the embedding service. After migration, review the destination and document count and confirm locally before enabling it.

Review [metadata suggestions](settings.md#ai) before allowing requests to a language model. Run `depaper check --ai` to see the service address and document count. A saved switch does not approve any transfer. After checking the destination, enter its key again if the existing key has no recorded service. Keep the local approval out of trial copies.

Old sessions and the work that waits in the message broker do not move across, for example uploads that no task has finished. Keep the files for uploads you have to submit again. The list of finished tasks comes along.

### Check scanner jobs

Use the trial consumption folder. Number the test pages so you can check the order and tell whether a page is missing.

- **[Split a scan](imports.md#split-a-scan).** With separator retention off, try two letters with a `PATCHT` sheet between them, then a scan of just that sheet. Expect two documents from the first scan and a failed task from the second. In v3.6.3 the empty result could look successful. Depaper also marks the parent task as failed if any part fails. Check which parts succeeded before submitting anything again.
- **[Scan both sides](imports.md#scan-both-sides-in-two-passes).** Send fronts 1 and 3 first, then backs 4 and 2. Open the combined PDF and check for pages 1 through 4 in order. With more backs than fronts, v3.6.3 could discard both inputs. Depaper reports the mismatch on the second task. If the backs never arrive, the first task changes to a failure after 30 minutes. Move any remaining files out of the folder and start again with the fronts.

For these new scans, open **Tasks** as a superuser and choose **Download original** on the parent task or on each pass. Compare the bytes with the input, including a TIFF if you use one. Allow room in the media backup for `documents/depaper-scans` as well as the documents. An [export](export.md#names) keeps saved inputs in `scan_sources`. Restoring a saved first pass ends the wait for the backs. Start both passes again.

### Check backup jobs

Try the job with a new name and without `-d`. Keep the old backups offline. For example, `document_exporter ../export -z -zn letters.2026` writes `letters.2026.zip`. In v3.6.3 it could replace `letters.zip`. Check the name that your copy and restore scripts expect.

- **ZIP.** Depaper [checks the new ZIP](export.md#write-one-zip-file) before publishing it. Even without `-d`, replacement requires a recognized backup and a file system that supports atomic exchange. With `-z -d`, [cleanup](export.md#remove-older-zip-backups) can remove other verified exports in that directory after publication, including compatible exports from another installation. Use a separate directory for each installation.
- **Folder.** Keep unrelated files out of the destination. An export replaces a file that has the name of one of its own. [Folder cleanup](export.md#delete-old-files) deletes only unchanged files of earlier exports. Use a fresh private directory for each run.
- **Access.** An [export passphrase](export.md#protect-credentials) protects selected credentials. Anyone with the backup can still read documents, extracted text and saved scans, including pages that never became documents.

[Restore the trial export](export.md#import-an-export) into another empty, isolated installation. Check the document count, download an original and compare it with the test input. Verify the saved scans from **Tasks** there too. Keep the stopped installation backup for rollback.

### Check sign-in through a provider

**Before the first sign-in**, keep password sign-in available on the trial server. Set `PAPERLESS_DISABLE_REGULAR_LOGIN=false` and restart the trial service if you changed the setting. Open `/accounts/login/?loggedout=1` to skip automatic redirection. Test a local administrator account before trying a linked account in another browser.

1. Review the [OpenID Connect settings](settings.md#openid-connect-settings). Record any settings stored only in the old database. Configure the provider in the trial environment and register its callback at the trial address. Keep each `provider_id` with its original issuer. Depaper uses that ID and the provider's subject to find a link. A matching email address alone cannot identify the account.
2. Set `PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS=false` and `PAPERLESS_ACCOUNT_ALLOW_SIGNUPS=false` in the trial. Restart the service with those settings. Sign in with a linked account that has limited permissions. If asked, complete the local second step. In [Your account](profile.md), check the username and the linked provider. If sign-in fails, check the issuer, subject and provider ID before allowing new accounts.
3. If you also use an [application](application-sign-in.md), start a new session against the trial address. Compare the user ID and username with those in the old archive. Check that the account can open a document shared with it and cannot see a private document of another user. Keep session and API tokens out of the report.
4. Compare group memberships and administrator rights before and after the provider sign-in. With `PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS=true`, an empty or missing claim clears all memberships, including those assigned by hand. The superuser and staff group settings can change roles even when group synchronization is off.

**If the last administrator loses access**, look for the warning in the server log. Run `depaper createsuperuser` on that server. In the trial Compose project, use `docker compose -f compose.trial.yaml -p depaper-trial exec webserver depaper createsuperuser`. Choose a new local account and sign in through the password page above. Correct the group assignment at the provider. Verify administrator access in a fresh session before restoring the intended password and registration settings.

## The message broker

Depaper needs no Redis or Valkey. The service and its settings can stay in the compose file. If no other program uses the broker, you can remove:

- the service, often with the name `broker`, and its volume
- the line `broker` in `depends_on` of the web server
- the settings `PAPERLESS_REDIS`, `PAPERLESS_REDIS_PREFIX`, `PAPERLESS_CHANNELS_BACKEND` and `PAPERLESS_CACHE_BACKEND`

The container of a removed service goes on running until you start the project once with `--remove-orphans`. In a trial, always name the file and the project. Without them, Compose takes the original file and starts paperless-ngx.

```sh
docker compose -f compose.trial.yaml -p depaper-trial up -d --remove-orphans
```

Keep them as long as you may go back to paperless-ngx, because it does not start without a broker.

## Tika and Gotenberg

Depaper reads [office files](imports.md#office-files) and [mails](imports.md#mails) itself. The two services and their settings can stay in the compose file, and Depaper sends nothing to them. If no other program uses them, you can remove:

- the services, often with the names `tika` and `gotenberg`
- their lines in `depends_on` of the web server
- the settings `PAPERLESS_TIKA_ENDPOINT` and `PAPERLESS_TIKA_GOTENBERG_ENDPOINT`

`PAPERLESS_TIKA_ENABLED` still has a meaning: `false` refuses office files. If the setting is not there, paperless-ngx refuses them and Depaper imports them. The log of the takeover says so. Mails are imported with each value.

Depaper imports all types of office files that paperless-ngx imports with the two services, see the table in [imports.md](imports.md#office-files). It also imports [mail files](imports.md#mails), which need the services there too. The documents that you have keep their text and their archive files.

## Settings and differences

Check `PAPERLESS_OCR_USER_ARGS` before the first start. Paperless-ngx v3.6.3 silently ignores malformed JSON. Depaper stops and reports the variable and the position of the error. A valid JSON value other than an object can also leave you without the intended options. Check the startup warnings and the [list of supported options](decisions/document-engines.md#paperless_ocr_user_args). A bad value for a known option in the application configuration generates a warning during import. The other options still apply.

If a setting comes from a [secret file](settings.md#secret-files), Depaper removes one line break at the end of the file, because most editors add one. v3.6.3 keeps it. So if the password in the database server really ends with a line break, set a new one.

Check the first-start log and [settings reference](settings.md#messages-at-the-start) before relying on an option. Depaper lists configured options with no effect. The [settings catalog](settings-without-effect.md) lists the options that this revision knows and why they have no effect. Before reconnecting scripts or clients, check the [API changes by operation](migration-api.md). The sections below explain differences in daily use.

API errors use JSON. Failed tasks give a reason and omit the internal traceback. A request to create or change an object may return only its ID to an account that can make the change but cannot see the object. Depaper refuses to delete users who still own documents or other records. Give their objects to another owner before deleting them, or set the users inactive.

If a user you chose as the default owner is deleted, new objects belong to their author again. Check the default before creating more objects. The [profile API](profile.md) adds `fields` and `has_auth_token`. Calling `disconnect_social_account` with a missing or invalid ID returns HTTP 400 with a JSON reason. The server also refuses to disconnect your last identity provider with HTTP 400 if you have no password. Set a password first.

Somebody who manages accounts and is no superuser can give others only rights that they have themselves. They cannot change a superuser, and they cannot give or take the marks for superuser and staff. If an account has rights that they lack, also rights for single objects, they cannot set its password, user name or mail address, and cannot turn it on again. The same holds for a staff account if they are not staff. The answer is 403. A script that creates accounts may need a superuser.

When you [send documents by mail](documents.md#send-documents-by-mail), the newest version of each document is attached. Each user can send to 200 recipients per hour. An address counts again in each message. If the server responds with HTTP 429, wait for the number of seconds in `Retry-After`.

For a [reverse proxy](reverse-proxy.md), allow browser origins as needed. `http://localhost:8000` is no allowed origin by default. `X-Forwarded-For` counts only from `PAPERLESS_TRUSTED_PROXIES`. The list accepts IP addresses or networks and does not have to match the proxy count. `PAPERLESS_FORCE_SCRIPT_NAME` cannot start with a Depaper route such as `/documents`, and `PAPERLESS_STATIC_URL` cannot serve assets from another host.

Review the [maintenance commands](commands.md) and [settings without an effect](settings-without-effect.md) before the switch. Depaper can [restore an export](export.md#import-an-export) into an empty archive. Keep the pre-switch backup for rollback because paperless-ngx cannot import a Depaper export.

Two things differ with languages. In the container, `PAPERLESS_OCR_LANGUAGES` also works without root, because the [data of the languages](image.md#other-languages) goes into the data folder. In the web interface, a date field begins with the day for Turkish and Arabic, as people write it there.

### Notifications

Before enabling outgoing mail, check the saved addresses of imported accounts. Depaper sends [account change notices](settings.md#account-change-notices) after a password or address change, creation of an API token or removal of the second factor. A notice includes the time and the client's IP address when available. It goes to the address on file before the change, even if nobody confirmed it. Keep a trial disconnected from real mail servers.

The bell keeps errors and the results of imports and bulk work during the current page session. Short confirmations disappear with their popup. If the live connection drops, Depaper reconnects and reloads the visible archive data. The upload panel receives progress and task results through the live connection. It asks the HTTP API for tasks while the connection is down or if the proxy drops the `imports=1` query.

## File names

`PAPERLESS_FILENAME_FORMAT` and the storage paths go on working. The first start moves no file. A document that you change can get another name for its files, as in paperless-ngx. A new template or a new name of a storage path moves the files of all its documents, as in paperless-ngx. The deletion of a tag, a correspondent or a document type also gives new names to the files of its documents, and paperless-ngx waits for the next change of each document. [A few templates](file-names.md#differences-from-paperless-ngx) give another name than in paperless-ngx, for example one with `lipsum()`. Look at the log of the first start: it names a mistake in your format, and shows the new form of an old one.

### New names for files

paperless-ngx knows your files by the names that they have at the takeover. So when Depaper gives a file a new name, the old one stays beside it until the old data is gone. Both names lead to the same file, so this needs no space.

If you go back to paperless-ngx:

- It finds its files, with the titles and names of the moment of the takeover.
- It does not know the new names. Its check of the files still ends with success, but its log names files without a document. These are the new names, the originals, archive files and thumbnails of documents that only Depaper has, and the small files `.depaper-archive`. `depaper old-database report` lists the old and the new name of each file, so run it before you go back. You can delete the new names by hand. **Never delete a file from this list as long as Depaper is your archive.**
- A file has two names, and it is still one file. If paperless-ngx changes its content, both names show the new one.
- It takes the mails again that Depaper has imported and that are still in their folders, because its records of mails are the ones from before the takeover.

On a disk that cannot give a file two names, such as exFAT and many network shares, Depaper moves no file from the takeover until the old data is gone. [file-names.md](file-names.md#beside-an-old-installation) has the details.

## OCR templates

Depaper keeps your templates and their zones. Enabled templates can fill in fields on new documents and replace values when a document gets a new version. Moving the archive does not run the templates on its existing files. You can [preview a zone or run a template](imports.md#ocr-templates) through the API.

Before running a template on existing documents, [check a numeric zone](ocr-templates.md#check-the-value) with two separate numbers. With `Lot 4 of 7`, v3.6.3 could store `47` in an integer field. Depaper leaves the value unchanged. Narrow the zone to one number or use an explicit format for two zones.

Transfer a template before deleting its owner. Depaper blocks the deletion to keep a private template from becoming public. On MariaDB, the combined field formats of a template must fit in 65,535 bytes of JSON, including quotes and escapes.

## Workflows

**Your workflows come along, and Depaper runs them on import, after changes, on a schedule and on request.** The actions "assign", "remove" and "move to trash" work. A new document has the right owner and the right permissions from its first moment. [workflows.md](workflows.md#when-they-run) has the rules.

**Keep outbound mail off during a trial.** Turn off workflows with mail actions in the copy or start without `PAPERLESS_EMAIL_HOST` and SMTP credentials. A database copy of a running Depaper installation can include approved rules and waiting messages. At startup and during `depaper migrate` the log counts enabled workflows with mail actions and those pending review. Stopping scheduled mailbox checks alone allows outgoing mail.

On takeover, after restoring an export, or when upgrading from a version without workflow mail, a local superuser must [review the mail actions](workflows.md#send-mail) before they send anything. Check recipients and original attachments. A data-only restore cancels waiting messages for replaced workflows and documents. The export contains neither the mail queue nor local approval.

A direct takeover preserves the history and enabled state of scheduled workflows. An export lacks the history. When restoring from one, Depaper turns off workflows with a schedule so they cannot process documents a second time on their own. Open **Workflows** to review [how many documents are due](workflows.md#run-a-workflow-on-a-schedule) before enabling each rule.

Check reminders based on custom date fields. For example, a reminder set for 366 days after the field date could be skipped in v3.6.3 even on the day it was due. Depaper counts the 365-day limit from the due date. Review rules that change ownership or move documents to the trash before restoring the [regular checks](settings.md#regular-jobs).

The search finds a title that a scheduled or manual workflow has changed. In v3.6.3 it found the old one until the next change of the document.

After an edit, workflows run in the background. Until they finish, a change to the owner or permissions made by a workflow has yet to take effect. Check who can see the document before you edit sensitive data.

**Check webhooks before starting a copy.** An existing Depaper database can contain locally approved rules and queued requests. For a trial set `PAPERLESS_WEBHOOKS_ALLOWED_SCHEMES` to an empty value to block outgoing webhooks. Make the trial on a copy. A blocked request will not retry.

Webhooks from a takeover, a restored export or an earlier version without delivery stay paused. A local superuser must [review and approve them](workflows.md#send-a-webhook) separately from mail. With an original attachment, every parameter will reach the receiver even when JSON is selected. In v3.6.3 the receiver could get only the file. Check the fields and [network settings](settings.md#webhooks) first. Internal destinations require explicit permission on all installations.

Review [external OCR](settings.md#external-ocr) before activating it on
the new server. Earlier addresses, keys and rules alone cannot send a
file. Approve the address and mode locally only after checking who can
start a reading. In `always` mode, every eligible file goes to the service.

**Check workflows that move a file to the trash at the start of an import.** Earlier versions of Depaper imported the document. Depaper now keeps the input privately with its task and skips the document. An action that needs the stored document can [prevent the skip](workflows.md). Review rules for incoming mail before enabling them.

The action that removes a password does not work yet ([#207](https://github.com/stokaro/depaper/issues/207)). The other actions run, and the ones that send something need a [local approval](install.md#change-a-local-approval) first. A missing action prevents a move to the trash. The log names each action that the server leaves out.

**A user who gets documents from a workflow cannot be deleted.** Change the workflow first, or set the account inactive.

## Mail rules

- **Spaces around a comma do not count** in the patterns for names of attachments, for example `*.pdf, invoice*`. In v3.6.3, the part after the space fits no file. So a rule can find more attachments than before. Look at the patterns in the trial.
- **After the import of an [export](export.md#what-is-not-in-it), a rule can fetch an old mail again,** because an export has no record of the mails that were handled. Set `PAPERLESS_EMAIL_TASK_CRON=disable` before such an import, and look at the folders of the mailbox before you turn the schedule on. A direct takeover keeps these records.

[mail.md](mail.md) has all rules.

## Passwords of mail accounts and workflows

- **Depaper encrypts them with `PAPERLESS_SECRET_KEY`.** This holds for the passwords of mail accounts, and for the passwords and the headers of webhooks in workflows. So keep the key of paperless-ngx, and do not change it later without a reason. After a change, nobody can read these values, and you have to enter them again. The log names the accounts and the workflows.
- **Depaper also encrypts the API keys of the application configuration.** If the key changes, the log names the settings that need a replacement. Restore the previous server key or enter new API keys. Protect [exports and earlier backups](decisions/stored-secrets.md) as carefully as the archive.
- **The old data still has them in clear text**, and so does each backup of it. `depaper old-database report` says how many there are.
- **Only users who may change workflows read the passwords and headers of a workflow.** A script with another account gets asterisks.
- **A script that changes the server of an account needs the password.** A request that changes `imap_server`, `imap_port` or `imap_security` must also have the real password, not the asterisks of an answer. Otherwise the answer is 400.

[The record about stored secrets](decisions/stored-secrets.md) has the reasons.

## The consumption folder

The folder and its settings work as before. At the first start, Depaper tries every file in the folder once, also those that failed in paperless-ngx long ago. The log says how many there are. If you do not want this, move them away before the start.

These things are different:

- `PAPERLESS_CONSUMER_DISABLE=false` leaves the folder on. In v3.6.3, each value turns it off, also `false`. If your configuration has `false` and you want no imports from the folder, write `true`.
- Files that are there at the start wait for the stability delay like all others. v3.6.3 imports them at once, also when somebody still writes to them.
- `PAPERLESS_CONSUMER_IGNORE_DIRS` counts only for folders below the consumption folder. In v3.6.3, a folder above it with such a name hides everything.
- Depaper follows no links in the folder.
- With [two-sided scans](imports.md#scan-both-sides-in-two-passes), each folder has its own waiting file. Files in different folders never become one document.
- Depaper does not start if the consumption folder can lead to its own files, for example if it is above the media folder and `PAPERLESS_CONSUMER_RECURSIVE` is on. v3.6.3 starts with such settings. [imports.md](imports.md#where-the-folder-can-be) has the rules.
- `document_consumer` refuses the media folder of another installation, because it would empty this archive: it deletes each file after its import. Copy the originals to another folder and name that one.
- Some files that v3.6.3 takes stay in the folder without a message: those that end in `.srt`, `.bat`, `.c`, `.h`, `.ksh` and `.pl`.
- A pattern with a mistake in `PAPERLESS_CONSUMER_IGNORE_PATTERNS` stops the start. v3.6.3 starts, and imports nothing from the folder.

The patterns can have lookahead, lookbehind and backreferences. Most patterns from paperless-ngx mean the same. Python, the language of paperless-ngx, reads these in another way:

| Pattern | In Python | In Depaper |
| --- | --- | --- |
| `$` | the end of the name, or before a line break at the end | only the end of the name |
| `\Z` | only the end of the name | the end of the name, or before a line break at the end. `\z` is only the end |
| `[[a]` | `[` or `a` | a mistake. Write `[\[a]` |
| `[a&&b]` | `a`, `&` or `b` | what is in both parts, here nothing. Write `[a&b]` |
| `(?a)`, `\07`, `\N{BULLET}` | ASCII only, a character by its number, a character by its name | `(?a)` and `\07` are mistakes, and `\N` is each character but a line break. Write `[0-9]`, `\x07` or the character itself |

A pattern that needs very many steps for a name decides nothing in Depaper. The file stays, and the log names both. Python goes on until it has an answer, and with some patterns this takes hours.

## Rules of tags, correspondents, types and paths

A takeover brings all rules along, and they find the same documents, with a few differences:

- A term that begins or ends with a sign, such as `Inc.` or `C++`, fits before a space too. In v3.6.3 it needs a letter there. So a rule can find more documents than before.
- A rule with only a space in quotes fits nothing. In v3.6.3 it fits each document.
- A few rare parts of regular expressions are missing. The log of the takeover names the labels with such a rule, and so does the log of each import. Such a rule fits nothing until somebody changes it.

[matching.md](matching.md) explains the rules. For the rule "Automatic", Depaper cannot use what paperless-ngx has learned. It learns from your documents itself, soon after the first start, see [automatic-matching.md](automatic-matching.md). The list of tasks has an entry for a training only when something had changed, and not for each time in `PAPERLESS_TRAIN_TASK_CRON`.

Before running an existing `document_retagger --overwrite` job, [preview its changes](commands.md#apply-matching-rules-again). In a trial with paperless-ngx v3.6.3, the preview counted tags that stayed, a disabled rule with old text lost its tag, and a new tag was missing from search. Depaper reports the difference, keeps tags with disabled rules and parents of retained tags, and updates search after each change.

## The history of documents

Depaper takes the history over and goes on with it. `PAPERLESS_AUDIT_LOG_ENABLED` and the command [`prune_audit_logs`](commands.md) work as before. Some answers are different, also for old entries:

- A name of a tag is there only for somebody who may see the tag now. The others see how many tags are missing. v3.6.3 shows the names to everybody who can read the history. [Who sees what](documents.md#who-sees-what) has the other rules, for example for custom fields and for paths of files. Superusers see everything.
- If several tags of different owners had the same name, nobody knows which one an old entry means. So only superusers see the name in it.
- A new entry about a note names the user who wrote or deleted the note.
- The value of a link has its full text. v3.6.3 shows only `https`.

A script that expects a name in each entry can use the account of a superuser.

## Share links

Single-document links keep their addresses. Two rules can affect downloads.

- **A link works only as long as its creator can open the document.** It stops when the account is deactivated or deleted, or loses the right to see the document. The log of the takeover says how many links this is about. `GET /api/share_links/?link_details=true` as a superuser lists them with the state `creator_without_right`. Give the account the right again, or make a new link.
- **A link for the original shows the newest version** of the document, and not its first file.

**Check public ZIP files after migration.** In paperless-ngx v3.6.3 a public ZIP can still contain a document after permanent deletion, even when the list of documents is empty. Depaper checks each ready [bundle](share-links.md#bundles) before it serves the first request. The same check runs on an upgrade from a Depaper database without ZIP checksums. Allow space in the data directory for a temporary copy of the largest ZIP and for any files that need quarantine.

A verified ZIP keeps its original address and bytes. Moving documents to the trash or changing permissions does not revoke a finished ZIP. To end access, delete the bundle.

As a superuser, follow these steps in the web interface. Open **Share links**, then **Several documents**. A blocked ZIP shows why Depaper could not verify it. Choose **Pack again** to review the current document or version IDs. If you want everyone with the original address to have those files, choose **Rebuild and publish**. This may publish newer versions. Cancel to leave the link blocked. If the list is empty, the link cannot be reopened until it has a document to share.

You can also use the API.

1. As a superuser, request `GET /api/share_link_bundles/?bundle_details=true`. Look for a failed bundle with `last_error.exception_type` set to `QuarantinedBundle`. The start log gives its ID. The original URL returns 503 while blocked.
2. Check its current documents. A file can be missing, unreadable or impossible to match to the remaining documents and versions. Depaper keeps a readable suspect ZIP in a private file named `depaper-quarantine-bundle-<id>-*` in the data directory. Keep this directory private. Exports exclude that copy. The old installation keeps its original file, so restarting it can expose the deleted document again.
3. To publish the current documents, request `POST /api/share_link_bundles/<id>/rebuild/`. This can publish newer versions. The creator must still have access. Wait for `ready` before using the same address. You can also leave the bundle blocked or delete it. Depaper never republishes a quarantined ZIP automatically.

[Share links](share-links.md) has all rules.

## Notes on documents

All notes are there after the takeover, also those of a single version. `PUT` and `PATCH` for notes answer with the status 405 instead of 403, because nobody can change a note.

## Duplicates

`duplicate_documents` and the filter `has_duplicates` show a copy in the trash only to its owner. v3.6.3 shows the title of such a copy to everybody with whom the owner had shared it, although these users get 404 for the document itself.

The same holds for tasks. If an import finds a file that the archive has already, the task names the other document only to somebody who may see it. For everybody else, the reason is general, and the lists of IDs are empty.

## The date of a new document

The settings for dates work as before. Depaper finds some [dates on the paper](imports.md#the-date-on-the-paper) that v3.6.3 does not find, so a new document can get another date than there. The documents that you have keep theirs.

| Text | v3.6.3 | Depaper |
| --- | --- | --- |
| `Invoice 2021-04-03`, `2021-04-03T10:00` | no date | 3 April 2021 |
| `03. 04. 2021`, `03 / 04 / 2021` | no date | 3 April 2021 |
| `3rd of April 2021` | 1 April 2021 | 3 April 2021 |
| `10.12.10.11` | 10 December 2010 | no date |

- A Python package that replaces the search for dates has no effect.
- `PAPERLESS_DATE_ORDER` with a wrong value gives a warning, and `DMY` counts. v3.6.3 finds no dates then.

## Document selections and validation

When reading `selection_data`, match each count to its field by `id`. Depaper returns the entries in ID order. A document link supplied at upload time adds a field at both ends immediately. In v3.6.3 the other end can be missing until a later change. This affects the counts, the `has_custom_fields` filter and queries for linked documents.

A request to change `custom_fields` can fail in two ways. If an entry omits a required key, the response has a list in the order sent. An empty object marks a valid entry. If a value does not fit its field, the response names the positions of the errors, starting at `0`. In either case, fix the errors and send the whole list again.

When moving a script from v3.6.3, read the fields again after a failed edit. We tried a list of three fields with no `value` key in the middle entry. On API versions 9 and 10, v3.6.3 returned 400 but saved the first and last values. When a different entry also lacked the `field` key, it returned 500. Depaper returns 400 for both requests and keeps all previous values.

For `merge_as_versions/`, an unknown or hidden file gives an error under `documents`. A single visible document gives an error under `non_field_errors` because a merge needs at least two.

Check the HTTP status before reading an error. On some refused bulk operations v3.6.3 sends an HTML page. Depaper sends JSON. For suggestions about a document the caller cannot see, Depaper returns 404 just as it does for a missing document. The reference can return 403.

## Changes of many documents

`POST /api/documents/bulk_edit/` works as before for scripts, with these differences:

- `set_permissions` without `owner` keeps the owner of each document. v3.6.3 takes it away, and then every user with the permission to view documents can see them. Send `"owner": null` if you want that. A request that has only `owner` works too.
- `modify_custom_fields` with a list of IDs keeps the values of documents that have the field already. v3.6.3 clears them. To clear a value, send an object with `null` for the field.
- A document that the user cannot see gets the same answer as one that does not exist: 400. v3.6.3 answers 403. The same holds for `POST /api/documents/selection_data/`.
- A tag, a correspondent or another object that the user cannot see counts as missing, as in a change of one document.
- `all` needs the field `filters`. Without it, the answer is 400. v3.6.3 takes all documents of the archive then, also when a script writes `filter` by mistake. Send `"filters": {}` if you mean all of them. The same holds for `POST /api/documents/selection_data/`.
- A filter with an unknown name or a value that Depaper cannot read is an error, and nothing changes. v3.6.3 is less strict here. Otherwise a spelling mistake in a script could change more documents than you wanted.
- One request has a limit, and v3.6.3 has none. It can write 100,000 tags, fields, permissions and links in all selected documents together, and a link counts twice. The new values can have 32 MiB together. Above the limit, the answer is 400 and names it. Send several requests with fewer documents then. One simple thing works for any number of documents, for example one tag, one correspondent, one field with a short value or with one link, or one user in the permissions.
- A document that has everything already keeps its `modified`. v3.6.3 does the same for one tag or one correspondent, but changes the time after `modify_tags` and `modify_custom_fields`.
- A value that does not fit its field is an error under `non_field_errors`. v3.6.3 has it under `add_custom_fields`.
- Changes to metadata are all or nothing. If the server stops during such an edit, the task fails and no document changes.
- The history has the same form as after a change of one document, and no entry for a document that had the value already.
- [Manual runs](workflows.md#run-a-workflow-by-hand) with `run_workflow` save each document separately. Check the documents before you repeat an interrupted task. Automatic workflows can run after a user edit.
- [Older bulk operations](documents.md#older-bulk-operations) still work in versions 9 and 10. Check the log for old method names and the paths that replace them. Look for parameter errors under `non_field_errors` and errors in the list of PDF operations under `operations`. The [same rules for page changes](#changes-of-pages-and-documents-that-become-one) apply to the older methods. A split can make up to 10,000 files. An edit that leaves no pages fails in the page task. In v3.6.3 the page task can succeed and the following import fails instead.

## The files of many documents

Scripts can use `POST /api/documents/bulk_download/`. Allow enough space for the [finished ZIP file](documents.md#the-files-of-many-documents) in `PAPERLESS_SCRATCH_DIR`. Check these differences before migrating.

- A file that is missing on the server does not end the download. `missing-files.txt` in the ZIP file names it. v3.6.3 answers 500 for the whole selection.
- Two names that differ only in their case count as the same name, and the second one gets a number.
- With `follow_formatting`, a character that Windows does not allow in a name becomes `-`.

## Changes of pages, and documents that become one

`rotate/`, `edit_pdf/`, `remove_password/`, `merge/` and `merge_as_versions/` below `/api/documents/` work as before for scripts, with these differences:

- The result of the task names what the operation left out. `left_out` has the number and the reason of each document, for example a text file in `merge/`. `without_bookmarks` has the documents whose bookmarks are not in the joined file. v3.6.3 leaves them out without a word.
- `delete_original` with several new documents: the old one keeps its archive serial number in the trash. v3.6.3 removes it. A single new document gets the number, as before.
- `delete_original` and `delete_originals` work only after all new documents are stored. If one import fails, all old documents stay. They stay also if somebody has stored another version of one of them meanwhile, because the new documents do not have it. Then the result of the last import has `originals_kept`, with the number and the reason of each document. v3.6.3 has no such field.
- `edit_pdf/` without a `doc` for a new document in between is an error, for example with only 0 and 2. An empty list in `documents` is 400 there, and not 500.
- `merge/` with a `metadata_document_id` that is not in `documents` is 400 at once. In v3.6.3 the task fails later.
- `rotate/`, `edit_pdf/` and `remove_password/` make at most 10,000 new files with one request. For more documents, send several requests.
- `rotate/` with 0 degrees changes nothing, and makes no version.
- Spaces at the start and the end belong to the password in `remove_password/`. v3.6.3 cuts them off, so a password with such a space cannot open a file there.
- `merge_as_versions/` moves the notes to the document that stays. In v3.6.3 they stay with the version, where no page shows them. In both, whoever can see the document that stays can read the notes of the others too.
- The name of the new file from `merge/` has at most 255 bytes. With very many documents, the last numbers are missing in it.
- `rotate/` takes `all` only together with `filters`, like `bulk_edit/`.

## The page of the tasks

- Only a task that has ended can be dismissed there. Otherwise nobody would see it when it fails later. `POST /api/tasks/acknowledge/` still takes every task, as before.
- "Dismiss all" dismisses what the filters of the page find. What ends while the question is open stays.
- A second import of the same file is marked, and leads to the older document.

## Users and groups in the web interface

- A new user is no administrator, unless somebody turns that on.
- The page opens with the right to view users, or with the right to view groups. It shows only the list that the user may see.
- Rights that the table does not show stay as they are, for example those of other programs that have used the same database.

## Custom file processors

Python packages registered under `paperless_ngx.parsers` have no effect in Depaper, even if a script in `/custom-cont-init.d` installs them. Remove the installation step from your trial copy. Stored documents keep their files and searchable text. You can open the document record and download the original even for an unfamiliar type. Keep a backup before trying to process it again. A new import needs a [supported format](imports.md). If only the plugin understood the file, convert a copy to a supported format first and keep the original. See the [decision](decisions/file-processors.md).

## What does not work yet

Depaper is in development. These functions of paperless-ngx v3.6.3 are missing or incomplete. Check them in a trial if you depend on one.

| Function | State |
| --- | --- |
| Releases and a published image | There are none yet, so you [build the image](#switch-the-compose-service) or take a [trial package](linux.md) ([#63](https://github.com/stokaro/depaper/issues/63)). |
| A workflow that removes the password of a PDF | The workflow and its passwords are kept, and the action does nothing ([#207](https://github.com/stokaro/depaper/issues/207)). [By hand](documents.md#editing-a-pdf) it works. |
| Office files from before Office 97 | Refused, with the reason in the task ([#295](https://github.com/stokaro/depaper/issues/295), [#349](https://github.com/stokaro/depaper/issues/349)). |
| Rare parts of office files, for example charts in old Excel files | The file is imported, and the task says [what is missing](imports.md#office-files) ([#295](https://github.com/stokaro/depaper/issues/295), [#348](https://github.com/stokaro/depaper/issues/348)). |
| Tables whose file has no results for its formulas | The cells are empty or 0, and the task says so ([#330](https://github.com/stokaro/depaper/issues/330)). |
| HEIC pictures, the usual format of photos on an iPhone | The public image refuses them and says why. HEIC documents that you have already stay, with their archive files. Send new photos as JPEG or PDF, or [build an image that reads HEIC](image.md#heic-pictures). |
| In a build that reads HEIC: pictures with more colors than usual, 4:2:2 from some cameras and 4:4:4 from programs | 4:2:2 and most of 4:4:4 are refused, with the reason in the task. Compare the colors of an accepted one with the original: in a rare case they can be wrong without a message. Pictures of a phone work ([#311](https://github.com/stokaro/depaper/issues/311)). |
| Backgrounds and very wide tables of mails | The text is complete, and the pages look simpler ([#420](https://github.com/stokaro/depaper/issues/420)). |
| ZIP exports with Zstandard | The command stops before it changes anything ([#534](https://github.com/stokaro/depaper/issues/534)). |

Each original stays in the archive as you sent it, also if a page does not show all of it. The [settings without an effect](settings-without-effect.md) are in a list of their own. The [open issues](https://github.com/stokaro/depaper/issues) have the current state.

## Administration

After sign-in an old `/admin/` bookmark opens Settings. Use Users and Groups for account rights and the object's sharing controls for individual grants. Check the takeover report for database identity providers and extra rights to delete objects. Test local administrator access before switching. Keep provider settings separately and verify that your sign-in method is supported before relying on it.

Ask each user to manage their own API token. The page shows it only after a click. Deactivate the account if access must stop immediately. Review linked accounts, confirmed addresses, group assignments and authentication methods at the identity provider. Record any database-only provider configuration before the move. There is no editor for it here. Use the history of the individual document to investigate changes. See the [administration decision](decisions/administration.md) for planned tools.

## Go back to paperless-ngx

Pause all writers before you switch. Download the originals and new versions added in Depaper that you need on the other side. Save any changed metadata you want to enter again. Back up the current Depaper database, data, and media before replacing volumes or running a new takeover. A Depaper export cannot be imported into paperless-ngx.

**Use the old database.** Stop Depaper, restore the original Compose configuration, and start the same paperless-ngx version you used for the takeover. Keep the original data and media mounts. For SQLite use `db.sqlite3`. For PostgreSQL or MariaDB use the original database with its old tables. The old application sees the archive as of the takeover, including its original users, rights and passwords. Password changes in Depaper have no effect there. Depaper-only documents, new versions and metadata are absent. Upload the saved originals again if you want them in paperless-ngx. [New names for files](#new-names-for-files) explains files that the old application can report as orphans. Leave them in place if you might use Depaper again.

**Restore the pre-switch backup.** Stop Depaper and any other writer. Restore the old database, data, and media from the same backup to clean volumes or directories. Point the original settings and image at those copies, and start paperless-ngx. All work after the backup is absent. Restore the broker and converters if you removed them.

With either route, check the document count, old passwords, search and downloads before you reopen the archive or resume the imports. Avoid changing files in place in the shared media folder. If you return to Depaper after using paperless-ngx again, a title, document number, or path can refer to different files in the two applications. Depaper reports missing or replaced files and documents seen only by paperless-ngx. See [files that both programs name](decisions/takeover.md#files-that-both-programs-name). Change accounts, rights, tokens and share links in both applications if you intend to use both over time.

### Old database commands

Keep the Compose file and project name from startup. For the trial, use `docker compose -f compose.trial.yaml -p depaper-trial run --rm webserver depaper old-database` followed by the subcommand. Before any replacement, run `docker compose -f compose.trial.yaml -p depaper-trial config` again. Verify the database host and name, the data and media mounts, and the project name. Check the mounted settings files too. Compose shows their paths, and the values inside can override the trial settings. Stop if any of them point at your working archive. Keep the output private. Without containers, use `depaper old-database` from the account that runs the service with the same settings.

- `report` lists missing files, documents only in the old database, file names retained for rollback, and files of deleted documents held for the old archive. It also reports how many old mail passwords are still in clear text. It writes no changes.
- `ignore` keeps the current Depaper archive and ends the warnings about the old database. To keep documents added during a return to paperless-ngx, download them there, switch back to Depaper, upload them with the metadata you need, and then use `ignore`. Use `ignore` directly if you intend to leave those documents in the old archive.
- `take-over` without an option is a preview. It says how many documents of Depaper would go, as an error with the exit code 1, and changes nothing. If you intend to do that, take a backup, keep originals and changes you need, then use `take-over --delete-depaper-data`. If Depaper has already taken the archive over, it also needs `--delete-changes-since-takeover`. The next start performs the replacement. The old application must be stopped.

When you have finished the trial and no longer need online rollback, keep a tested copy of the old archive first. On SQLite, with both services stopped, move `db.sqlite3` out of the data directory, with `db.sqlite3-shm` and `db.sqlite3-wal` if they are there. On PostgreSQL or MariaDB, back up the shared database, then remove only the tables you verified belong to the old application. The name of each table of Depaper begins with `depaper_`, and the [table inventory](database-tables.md#tables) lists them. These statements list all others. Compare the list with the tables of your backup, and name all of them in one `DROP TABLE` statement, because they refer to each other. Do not add `CASCADE` in PostgreSQL: without it, the server refuses if something else still needs a table. In MariaDB, run `SET FOREIGN_KEY_CHECKS = 0;` in the same session first.

```sql
-- PostgreSQL
SELECT tablename FROM pg_tables WHERE schemaname = 'public' AND tablename NOT LIKE 'depaper\_%';
-- MariaDB
SELECT table_name FROM information_schema.tables
    WHERE table_schema = DATABASE() AND table_name NOT LIKE 'depaper\_%';
```

If you cannot identify a table with certainty, keep it. At the next start the files retained only for deleted documents no longer need to stay. This step ends the way back through the old database. The pre-switch backup remains an option.

## Switch without containers

An installation of paperless-ngx directly on Linux runs four services, often in
`/opt/paperless`. The [Linux package](linux.md) of Depaper puts one service in
their place. It reads the same `paperless.conf`, and it uses `data`, `media` and
`consume` of the same folder. The old program stays where it is, so you can go
back.

First do all of this on a copy, on another machine without a connection to your
mailboxes and scanners, with the [precautions for a
trial](#from-paperless-ngx-to-depaper). They are only for the copy. For the real
switch, do the same steps again, with the live configuration. The example is for
`/opt/paperless`.

1. **Stop the old services and turn them off.** Their usual names are below. Also
   stop scanners, cron jobs and other programs that write to the folders.

   ```sh
   systemctl disable --now paperless-webserver.service paperless-consumer.service \
       paperless-task-queue.service paperless-scheduler.service
   systemctl disable --now paperless-webserver.socket   # if you have it
   pgrep -a -u paperless                                # must print nothing
   ```

   Stop all four. Depaper refuses to start while the old scheduler runs or while a
   program has `db.sqlite3` open. But it does not notice the other three services
   if the archive is in PostgreSQL or MariaDB.

2. **Make the backup.** It needs the database, `data`, `media` and `paperless.conf`
   of the same moment. With SQLite, the database is in `data`. With a database
   server, also make a dump with the tools of this server.

   ```sh
   install -d -m 700 /srv/backup/before-depaper
   cp -a /opt/paperless/data /opt/paperless/media /opt/paperless/paperless.conf \
       /srv/backup/before-depaper/
   ```
3. **Look at `paperless.conf`.** Keep `PAPERLESS_SECRET_KEY`, the settings of the
   database and your folders. Depaper reads the file in the installation, in
   `/etc` or in `/usr/local/etc`. If your old services set variables with
   `Environment=` or `EnvironmentFile=`, put these into `paperless.conf`.
4. **Prepare the host.** Depaper needs the [packages for scans and the musl
   loader](linux.md#prepare-the-host). It does not need Python or Redis.
5. **Install the service.** Extract the package and run `./install.sh` as root.
   The script adds the folder `/opt/paperless/program` and the service, and it
   makes root the owner of `/opt/paperless` itself. It changes nothing in the
   other folders, and it does not start anything yet.
6. **Check the owner of the files.** The service runs as `paperless`, the usual
   account of such an installation. It must own the three folders and must be able
   to read the configuration.

   ```sh
   ls -ld /opt/paperless/data /opt/paperless/media /opt/paperless/consume /opt/paperless/paperless.conf
   ```

   If they belong to another account, [let the service run as this
   account](../install/systemd/README.md#change-the-service). If they belong to
   root, give them to the service with `chown -R paperless:paperless`.
   Folders outside of `/opt/paperless` need an entry in the service too, see the
   same page.
7. **Check the settings.**

   ```sh
   cd /opt/paperless/program
   runuser --user paperless -- ./depaper check
   ```

   It changes no data. Resolve the errors. Then compare the lines
   `the archive is in` and `the folder for documents is` with your old
   installation. For SQLite, the first one names `depaper.sqlite3` in the folder
   with your `db.sqlite3`. Depaper cannot know that a wrong folder or database is
   wrong, and the next step takes over what is there.
8. **Start Depaper and read its log.** The first start takes the old database
   over. To do only this step, without the server, run `runuser --user paperless --
   ./depaper migrate`. Do not run it as root: the service could not open the new
   files.

   ```sh
   systemctl enable --now depaper.service
   journalctl --follow --unit depaper.service
   ```

   The server listens on port 8000 unless the configuration says something else.
   Use the [socket](linux.md#port-80) in place of `paperless-webserver.socket`.
9. **[Check the archive](#check-the-archive).** In place of the Compose commands,
   run `runuser --user paperless -- ./depaper document_sanity_checker
   --fail-on-errors` in `/opt/paperless/program`.

In a script or a cron job, replace `python3 manage.py document_exporter` by
`/opt/paperless/program/depaper document_exporter`, and do the same with the
[other commands](commands.md). Let it run as the account of the service.

**To go back,** read [Go back to paperless-ngx](#go-back-to-paperless-ngx) first.
In place of its Compose steps, save what you need from Depaper, and keep the list
of files with a new name:

```sh
cd /opt/paperless/program
runuser --user paperless -- ./depaper old-database report > /root/depaper-report.txt
```

Then turn Depaper off and the old services on again. Redis must run again too.
The folder of the installation gets its old owner back, usually `paperless`.

```sh
systemctl disable --now depaper.socket depaper.service
chown paperless /opt/paperless
systemctl enable --now paperless-webserver.service paperless-consumer.service \
    paperless-task-queue.service paperless-scheduler.service
```

Sign in, compare the number of documents, and download an original. The file check
of paperless-ngx can warn about files without a document. These are the small
files `.depaper-archive`, the files of documents that only Depaper has, and the
new names in the report. Leave them there if you may use Depaper again.

To use the backup instead, move `data` and `media` away, and copy both from
`/srv/backup/before-depaper` before you start the old services.

When you do not need the way back any more, you can delete the old program, for
example `src`, `static` and the Python environment in `/opt/paperless`. Keep
`program`, `data`, `media`, `consume` and `paperless.conf`.

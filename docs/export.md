# Exports

`document_exporter` writes documents and records to a folder or ZIP. The files have the names of the documents. JSON files describe them and the archive. Check [what the export leaves out](#what-is-not-in-it). To keep API tokens and pending tasks, [copy the stopped installation](restore.md#save-the-stopped-installation).

The first parts are for administrators. The [format](#the-format) and the [last part](#how-it-works) are for people who write programs.

[`document_importer`](#import-an-export) reads an export back into an empty archive, also one of paperless-ngx v3.6.3. paperless-ngx cannot import an export of Depaper, see [the decision](decisions/exports.md).

## Make a backup

Give each installation a private backup directory on encrypted storage. Keep it separate from the data, media, consumption and trash folders. Only the server account should be able to write there. Never mix folder exports, ZIP backups and unrelated files in one directory.

For regular backups, use a dedicated ZIP directory and the [nightly job](#schedule-a-nightly-backup). For a folder export, create a **new empty directory for each run**. Check the destination before starting. A file of yours that has the name of an exported file is replaced.

For example, for a one-time folder export from a standalone installation, run these commands as the server account. Use the same settings as the service. Start with a private parent directory and a [passphrase file](#protect-credentials) outside it. Choose a new name each time. If the directory exists, `mkdir` fails and the export does not run.

```sh
umask 077
mkdir /srv/backups/folder-01 &&
    depaper document_exporter /srv/backups/folder-01 --passphrase-file /run/secrets/backup
```

The server can keep accepting imports, searches and changes during the export.

- **The export has the state of its start.** A document that arrives a moment later is in the next one.
- **Existing jobs may reuse a folder.** The exporter compares size and modification time to decide what to copy again. If a name belonged to a different document it compares contents. With `-c` it reads and checks the copies. A crash while replacing files can leave a mixture of two backups. Keep both the interrupted directory and the last verified backup separate. Retry in a fresh directory.
- **Old files can remain**, including copies of deleted documents. [Folder cleanup](#delete-old-files) removes them if they have not changed. Keep nothing else in the folder.

Check the exit code before copying the backup elsewhere.

| Exit code | Meaning |
| --- | --- |
| 0 | The export is complete. |
| 1 | A file needs attention, the export failed or the command refused a combination such as `-z -c`. [Check the result](#if-something-is-wrong) before retrying. |
| 2 | The command could not parse the arguments, for example an unknown option. The export did not start. |

## Schedule a nightly backup

The [Compose installation](install.md) mounts the export volume at `/usr/src/paperless/export`. Start with an empty volume reserved for ZIP backups of this installation. Mount a separate [passphrase file](#protect-credentials) read-only at `/run/secrets/backup` in the webserver container. The standard installation does not include this file. Check that the server account can read it.

Run this once from the installation directory. Replace `archive` with your Docker context. Use the same Compose project and environment as the running server. The `-T` option lets the command run without a terminal.

```sh
docker --context archive compose exec -T webserver depaper document_exporter ../export -z --passphrase-file /run/secrets/backup
```

For a standalone installation, create a private directory at `/srv/backups/depaper` for the ZIP files. Run this as the server account with its usual configuration.

```sh
depaper document_exporter /srv/backups/depaper -z --passphrase-file /run/secrets/backup
```

After a successful restore test, schedule one command. For example, this entry in the crontab of the user who runs Compose starts at 02:15 on the host. Adjust the installation path, Docker executable and context. Make sure that user can reach the engine from cron.

```cron
15 2 * * * cd /srv/depaper && /usr/bin/docker --context archive compose exec -T webserver depaper document_exporter ../export -z --passphrase-file /run/secrets/backup
```

The job writes `export-YYYY-MM-DD.zip` using the archive time zone. A second successful run on the same date can **replace that day's ZIP**. To keep both, give the second run a new [name](#write-one-zip-file). Keep an independent copy of the last verified backup. Monitor the exit status and available space, also of the folder `.depaper-export`, where a killed job [leaves its copies](#what-a-stopped-export-leaves). This job keeps earlier days. Allow room for those files, a full working copy and the new ZIP. Set a retention policy for the independent copies.

Treat a failed job or a missed run as a missing backup, even if a ZIP with today's date exists. Check the error and fix the cause before retrying. Copy successful backups to private storage on a separate machine. Regularly [import a ZIP](#import-an-export) with its passphrase on an [isolated destination](restore.md#prepare-an-isolated-destination). Run `depaper document_sanity_checker --fail-on-errors` there and [compare the document count and selected originals](restore.md#check-the-restored-archive). Keep the passphrase separately. An export alone cannot recover [everything](#what-is-not-in-it).

## Protect credentials

Use a fresh destination and keep it private. Store a long, unique passphrase in a separate file that only the server account can read. Keep another copy of the passphrase in a password manager. For example, with the file mounted at `/run/secrets/backup`, use

```sh
docker --context archive compose exec -T webserver depaper document_exporter ../export -z -zn letters.2026 --passphrase-file /run/secrets/backup
```

For a folder export, omit `-z -zn letters.2026`. Use a regular UTF-8 file of up to 64 KiB outside the target, without hard links. One final LF or CRLF is optional. The command keeps spaces and refuses an empty passphrase. Both commands also accept `--passphrase <text>`. That option exposes the passphrase in the process list and can leave it in shell history.

**The documents and their text remain readable.** A passphrase protects selected fields in the records. It leaves other data such as user names, password hashes, notes and file names readable. Anyone with access to the backup can read a document even if the original application required a login.

Protection applies only to the new export. Older copies and extra files can contain readable secrets. If an earlier folder export has a public link in a file name, Depaper asks for a fresh folder and leaves the previous one alone.

## Write one ZIP file

Use an existing folder on a disk with room for both the complete folder export and the new ZIP. The previous backup stays there during the export. For example, this writes `letters.2026.zip` in the export folder.

```sh
document_exporter ../export -z -zn letters.2026
```

By default the name is `export-YYYY-MM-DD.zip`, with the date in the time zone of the archive. A name can contain dots. Give only a file name, without a path. Depaper keeps every part of it and adds `.zip` if needed. In v3.6.3 the last part could disappear, so check the name in a script before switching.

The command writes a fresh copy in a private folder, then packs it with ArcForge. Before publishing, it reads back the temporary ZIP, checks each checksum and compares names and sizes with the folder export. If an original is missing or damaged, the previous ZIP stays. A ZIP can contain readable passwords. Keep it as private as the archive.

An existing file can be replaced only if Depaper recognizes it as a previous export. This also applies without `-d`. Replacement is atomic. If the file system lacks atomic exchange, use a new name. After a sudden stop or an error writing to disk, look for a previous copy in a private `.depaper-previous-…` directory. Check both copies before choosing which one to keep. Later runs leave that directory alone.

Use a different directory for folder exports. A document in a folder export can itself be a ZIP file with the name you chose. Depaper refuses to write a ZIP beside a manifest or an unfinished folder export. After a sudden stop, unfinished copies stay in the `.depaper-export` folder, see [what a stopped export leaves](#what-a-stopped-export-leaves).

Large backups use ZIP64. The writer and the importer both allow up to two million files, including thumbnails, shared ZIPs and manifests. If you reach that limit, try a single manifest and omit thumbnails with `-nt`.

### Remove older ZIP backups

To keep previous backups, choose a different name and omit `-d`. With `-z -d`, Depaper removes other recognized ZIP exports in the same directory only after it has published and synced the new one. Use a separate directory for each installation. The export format does not identify which installation made the backup.

- Depaper checks the ZIP, the metadata, the records, the list of files and the document checksums. It recognizes Depaper formats 1 and 2 and compatible paperless-ngx 3.6.0 through 3.6.3 exports. It leaves files with unknown contents, extra members, damage, links and files in subdirectories alone. The reference command in v3.6.3 could remove unrelated files.
- For a protected Depaper ZIP, the current passphrase must also open the previous manifest and its protected fields. This includes replacement without `-d`. When changing passphrases use a new name. A protected paperless-ngx ZIP stays in place.
- A records-only ZIP (`--data-only`) can replace or remove other records-only Depaper exports. It keeps backups with documents. With `-na` or `-nt`, make sure you can do without the older copies of the archive files or thumbnails.
- Recognition can take time and temporary space. If the check cannot finish, the file stays. For example, Depaper skips a ZIP with more than 512 MiB of manifest and metadata files, metadata larger than 1 MiB or a document larger than the 64 GiB verification cache. Choose another name if the file you wanted to replace cannot be verified.

## If something is wrong

**Keep the last verified backup and the failed attempt separate.** Pause scheduled backups and other writers. Check the disk, mount and permissions first. Keep the document record and any remaining files. Never delete the document to make an export pass.

Run the [file check](file-check.md) against the affected installation. For example, as the service account with the server settings, run

```sh
depaper document_sanity_checker --fail-on-errors
```

The check reads originals, their versions and documents in the trash. It does not repair files. With this option the command returns 1 for a document error. Without it, the same report can have exit code 0. Read warnings too. A folder export can skip reading an unchanged file based on size and modification time. A successful export alone cannot rule out damage.

| Problem | What to keep and check |
| --- | --- |
| Missing original | Look for a missing volume or a read error. A new folder export without a usable copy returns 1 and publishes no new manifest. A reused folder may still have the old manifest. |
| Changed original | A new folder export can contain the changed bytes and a manifest. Check `depaper.damaged` in `metadata.json`. The command returns 1. Treat the result as evidence of the damage. |
| An older folder has a good copy | Depaper can keep that copy and still return 1. Preserve the whole folder. Check the backup independently before using it. |
| Missing or changed original during a ZIP export | The command returns 1 and leaves the previous ZIP in place. Its name and date can match the failed attempt. |
| Missing or damaged archive file or thumbnail | Check the original first. The [file report](file-check.md#what-it-finds) explains how to rebuild these files. A missing thumbnail alone can leave the export exit code at 0. |
| Unreadable password after a server key change | A protected export stops before publication. A plain folder export omits the unreadable password and returns 1. Check the server key and the [stored credentials](decisions/stored-secrets.md). |
| Interrupted folder replacement | The folder can contain parts of two exports. Preserve it and retry in a new empty directory without `-d`. |

For a missing or changed original, [restore a known good backup](#import-an-export) on a separate machine or [restore a stopped copy](restore.md#restore-the-stopped-copy). Run the file check there too. Compare the original with its recorded checksum. Account for changes since that backup before switching. Keep the current installation intact until you have verified the recovery. Never move files by hand in the media folder.

### What a stopped export leaves

An export that ends with an error or after the signal of `docker stop` removes its unfinished copies, if it has enough time. After a kill or a loss of power, they can stay in the folder `.depaper-export` of the target. They can contain documents and passwords, and they take space. **The next export does not use them and does not delete them,** because Depaper cannot tell them from files that somebody else has put there. It writes a warning to the log with the path and the number of files and folders.

Wait until no export runs. Look at the folder, and delete what you do not need. Leave the files `lock`, `mixed`, `placed`, `empty-start` and `other-start` where they are: the next export needs them to repair the target. `placed` has the names and checksums of the files that got their names before an export was complete.

If one of these five files is a link, has another content or has a second name, the export stops before it writes anything. Move that file away, and start the export again. If it is `mixed`, put a new empty file with this name in its place first. Without it, the export would trust the manifest of a folder that can have files of two exports.

## Import an export

An import fills an empty archive with everything from an export: after the loss of a computer, on another computer, or with another type of database. It also reads an export of paperless-ngx v3.6.3, so this is a second way from there, beside the [start with its data](migration.md).

**Isolate the destination before the first start.** Use a trusted backup. A restore can reconnect real mail accounts and make public links work again. The server can empty the trash on its next scheduled run. An export lacks mail history, so a rule can process old messages again.

1. Prepare an [isolated destination](restore.md#prepare-an-isolated-destination) with an empty database, empty media and consumption folders and its own server key. Keep it offline and disconnected from clients, scanners and mail. For a standalone trial, set `PAPERLESS_EMAIL_TASK_CRON=disable`, `PAPERLESS_EMPTY_TRASH_TASK_CRON=disable` and `PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON=disable` in the trial configuration.
2. Put a copy of the export where the trial can read it. For Compose, use the trial export volume at `/usr/src/paperless/export`. The top level of the folder or ZIP must contain `manifest.json`. For a [protected backup](#restore-a-backup-with-a-passphrase), supply the passphrase file separately.
3. Start the isolated installation. Use the trial directory and verify the destination before importing. The examples below use the Docker context `my-trial` and the project `archive-rehearsal`. Replace both with your trial names. Choose **one** import command. For a plain folder, run

```sh
docker --context my-trial compose -p archive-rehearsal exec -T webserver depaper document_importer ../export
```

After a successful import, [check the restored archive](restore.md#check-the-restored-archive) with an account from the backup. Compare document counts, original files and permissions. Review [scheduled workflows](workflows.md#run-a-workflow-on-a-schedule), mail rules, public links and trash retention before reconnecting anything. Keep only one installation connected to writers.

**The database gets all records together.** The command checks the records and file names first. It copies the files and checks their contents before it commits the records. After a failure, it removes its copies only if it can verify that the export still has the same data. The next server start checks interrupted imports too. Keep the original backup in place until the command finishes.

- **Set `PAPERLESS_SECRET_KEY` on the destination.** Depaper protects restored mail passwords, workflow secrets and API keys with this key before it commits the records.
- **Use a separate directory for each backup.** Depaper reads the split manifests of paperless-ngx in the export directory or its `json` subdirectory when the main manifest contains no documents. Files from an older split export could look like part of the backup. For a Depaper export, only the manifests listed in the main file count.

- **Allow space for the restored files.** The export stays as it is. For a ZIP file, also allow space for the unpacked export and 512 MiB of free space in `PAPERLESS_SCRATCH_DIR`. The command extracts into a private directory. It removes the directory after success or failure. After a sudden stop, the next server start removes abandoned working directories.
- **For a ZIP file**, give its path as the source, for example `document_importer ../export.zip`. Depaper checks the format and contents even when the name has no extension. It rejects duplicate or unsafe paths, links, unreadable entries and damaged archives. The limit is two million entries and 256 MiB for a decoder's dictionary or window.
- **Check public links after a restore.** Before saving the records, Depaper verifies the restored ZIP files against the documents in the backup. A valid link keeps its address and bytes. If a ZIP may contain a deleted file, Depaper [blocks its address and keeps a private copy](migration.md#share-links). Allow space in the data directory for the largest ZIP and for any private copies. If a link is still being packed on this server, let the task finish before replacing that link.
- With `--data-only`, the import clears any previous verification of the restored links. Downloads of those ZIP files stay blocked until the next start checks the files. Restart the server after the media folder is in place.
- **A full restore requires an empty archive.** With a document in it, also one in the trash, the command stops. Two archives would have documents with the same IDs. Another record with the ID of one in the export gets replaced. So a first user that you have created gives its place to the one of the export, with the password of the export.
- **IDs, names of files and times stay.** The import starts no workflow, and gives no file another name. If you want the names of your own [format](file-names.md), call `document_renamer` later.
- **The server can run meanwhile**, and the search finds the documents some minutes later.
- **Workflow mail stays paused after a restore.** An export includes the rule and its recipients. Pending messages and the administrator's approval stay on the original server. A local superuser must [review the mail action](workflows.md#send-mail) before it can send again. Check the original server for pending deliveries before retiring it.
- **If the command says that somebody here has the name of a user in the export**, give the user here another name. This happens if your first user has a name that has another ID in the export.
- **Use a trusted backup.** A passphrase in paperless-ngx v3.6.3 protects four values. It does not protect the files, user records or addresses of mail servers against changes.

### Restore a backup with a passphrase

For a protected folder or ZIP file from Depaper or paperless-ngx v3.6.3, supply the passphrase you saved at export time. For example, with the file mounted at `/run/secrets/backup`, run

```sh
docker --context my-trial compose -p archive-rehearsal exec -T webserver depaper document_importer ../export/letters.2026.zip --passphrase-file /run/secrets/backup
```

For a standalone installation, use the trial server account and configuration. Give the importer the actual path to the ZIP. Run the file check if the import succeeds.

```sh
depaper document_importer /srv/backups/depaper/letters.2026.zip --passphrase-file /run/secrets/backup &&
    depaper document_sanity_checker --fail-on-errors
```

Depaper checks its own manifest and the protected values before preparing the destination database. Mail credentials, API keys, workflow passwords and request headers enter temporary storage encrypted under the new server key. The remaining protected fields stay encrypted until needed for the restore. The [database](security.md#which-copies-need-protection) contains readable values such as authenticator secrets after recovery.

For v3.6.3 backups Depaper checks mail passwords, refresh tokens and both values of each social login token. It protects mail credentials with the destination key and discards social login tokens. If all four fields are empty or absent throughout a v3.6.3 backup, there is no value to check. The command still requires a passphrase. A plain export gives a warning and ignores either passphrase option.

### If you lose the passphrase

The default import stops on a missing or incorrect passphrase or a damaged protected field. There is no way to recover the lost values from the export. Keep the original backup. To recover the remaining records and files, start with an empty, isolated installation and use only a trusted backup. This mode cannot verify the protected manifest.

```sh
docker --context my-trial compose -p archive-rehearsal exec -T webserver depaper document_importer ../export/letters.2026.zip --skip-secrets
```

The command drops protected credentials and disables mail rules. For Depaper backups it also omits public links, clears protected settings and webhook details, disables workflows and deactivates users whose second factors would be lost. If necessary, create a new administrator with `createsuperuser`. Verify identities and set up new second factors before returning accounts to use. Check destinations, credentials and rules before enabling automation.

### Import options

| Option | Meaning |
| --- | --- |
| `--data-only` | Import only the records. The media folder must have the files already, and nobody looks at them. The archive can have documents then, and those with the same IDs get replaced. |
| `--skip-secrets` | [Recover without protected fields](#if-you-lose-the-passphrase). Incompatible with either passphrase option and with `--data-only`. |
| `--passphrase-file <file>` | Read a regular UTF-8 file of up to 64 KiB. Depaper removes one final LF or CRLF and keeps spaces. |
| `--passphrase <text>` | Supply the passphrase directly instead. Other users may see it in the process list and the shell may save it in its history. |
| `--batch-size <number>` | How many documents are read at once, 500 by default |
| `--no-progress-bar` | Do not say how many files are done |

The exit code is 0 after a success, 1 if nothing was imported, and 2 if an option is wrong.

| The export is from | What happens |
| --- | --- |
| Depaper, or paperless-ngx v3.6.3 | It works. |
| another version 3 of paperless-ngx | A warning, and then a try. Each record has to fit completely. |
| version 2 or older | The command stops. Upgrade the old installation to v3.6.3 first, and export it again. |

An export without archive files or thumbnails (`-na`, `-nt`) works too. The last lines of the command say how to make them again.

## Who can read it

Before choosing a destination, compare [what is readable in an export, the database and a copy of the server volumes](security.md#which-copies-need-protection).

**Anyone who gets a plain export can read its secrets.** [Protect credentials](#protect-credentials) before storing a backup on a shared disk. Keep the entire backup private even with a passphrase.

So all files and folders of an export belong to the user of the server, and nobody else on this computer can read them. A file that another program has written with other rights keeps them until its content changes. The rights do not help on a disk that has none, such as an SMB share, and not against somebody who gets the disk.

## Delete old files

For a folder export, `-d` deletes the files of earlier exports that this one does not need. It does this only after the export is complete. A [ZIP export](#write-one-zip-file) has separate rules.

**It deletes a file only if an earlier export has written it with this name and exactly this content.** The export reads the file for this. It takes a folder away if only such files were in it. Everything else stays:

- your own files and folders, also empty ones,
- a file of an earlier export that somebody has changed,
- links, and other disks that are mounted in the folder,
- files of the system or of a storage server, such as `lost+found`, `.DS_Store`, `@eaDir` and `.stfolder`,
- a file of which nobody knows the checksum, see below.

The log says how many files stay, and names some of them. Look at them, and delete them yourself if you do not need them. **They can be pages of a document that you have removed from the archive.**

**Nothing is deleted if the export has a damaged file.** An old file in the folder can be the last good copy of it, perhaps under another name. Repair the archive first, see [If something is wrong](#if-something-is-wrong).

The command knows the files from three places in the target:

| Place | Files |
| --- | --- |
| [`depaper-files.sha256`](#the-list-of-the-files) | All files of the last exports of Depaper. The command believes the list only if `metadata.json` or a note of a killed export has its checksum. |
| `manifest.json` | Originals, archive files and saved scans of an export without the list, for example one of paperless-ngx v3.6.3. The thumbnails, the logo and the ZIP files of share links have no checksum there, so they stay. From an export of paperless-ngx with a JSON file for each document, everything stays. |
| `.depaper-export/placed` | Files of exports that did not get complete |

After a loss of power, the last lines of these files can be missing. Then some old files stay too.

A wrong folder could cost you other files, so the command refuses

- a folder with other files and without an export. Leave it untouched and use a new empty directory,
- a folder that has the media folder, the data folder, the folder for new documents or the one for removed documents in it, or that is in one of them,
- a folder that has the documents of any archive at any depth, for example through a mount.

For this check, a complete export has `metadata.json` or the older `version.json`, and a `manifest.json` with a list of records. You can also retry a first folder export if Depaper recorded that it started in an empty directory. A ZIP file or a leftover work directory alone never qualifies a directory for deletion.

The files of the documents go too if this export does not have them. So `--data-only` with `-d` deletes all of them, `-na` with `-d` the archive files, and `-nt` with `-d` the thumbnails.

**Use one folder for one installation, and for nothing else.** The files do not say which installation has written them, so an export of another one into the same folder deletes them.

## Options

`document_exporter [options] <folder>`

| Option | Meaning |
| --- | --- |
| `-c`, `--compare-checksums` | Compare the copies by their content |
| `-cj`, `--compare-json` | Leave a JSON file as it is if nothing in it is new. This helps programs that copy only new files. |
| `-d`, `--delete` | [Delete the files of earlier folder exports](#delete-old-files) or [remove older ZIP backups](#remove-older-zip-backups) |
| `-f`, `--use-filename-format` | Use the names and folders of the media folder, see [file-names.md](file-names.md) |
| `-na`, `--no-archive` | Leave out the archive files |
| `-nt`, `--no-thumbnail` | Leave out the thumbnails |
| `-p`, `--use-folder-prefix` | Use the folders `originals`, `archive`, `thumbnails` and `json` |
| `-sm`, `--split-manifest` | Write one JSON file for each document, beside the one for all others |
| `--data-only` | Write only the JSON files |
| `--batch-size <number>` | How many documents are read at once, 500 by default |
| `--no-progress-bar` | Do not say how many files are done |
| `-z`, `--zip` | Write one [ZIP file](#write-one-zip-file). Omit `-c` and `-cj`. |
| `-zn`, `--zip-name <name>` | Name for the ZIP |
| `--zip-compression <method>` | With `-z`, use `deflated` (default), `stored`, `bzip2` or `lzma` |
| `--zip-compression-level <number>` | With `-z`, 0 to 9 for `deflated` or 1 to 9 for `bzip2`. Leave it out for the other methods. |

Depaper can read a ZIP with Zstandard compression. The ArcForge writer cannot yet create one. Asking for `zstd` stops the command before it changes the target. See [#534](https://github.com/stokaro/depaper/issues/534).

## Names

By default, a document has the name `<date> <correspondent> <title>` with the ending of its type: `2024-03-15 Acme Invoice.pdf`. Its archive file is `2024-03-15 Acme Invoice-archive.pdf`, its thumbnail `2024-03-15 Acme Invoice-thumbnail.webp`, and with `-sm` its JSON file `2024-03-15 Acme Invoice-manifest.json`.

- Characters that some systems do not allow become `-`, and a long name is cut so that all names of a document fit.
- If two documents have the same name, the second one gets `_01`. This is also so if only the case is different, because `Rent.pdf` and `rent.pdf` are one file on many disks.
- Files of share links for several documents are in `share_link_bundles`, and the logo is in `logo`.
- `depaper-files.sha256`, `manifest.json` and `metadata.json` are for the export itself. A document with such a path gets `_01`.
- At the top level, `.depaper-export` is reserved for the export in progress. A media path such as `.depaper-export/one.pdf` becomes `_.depaper-export/one.pdf` with `-f` and no folder prefix. The manifest uses the new name.
- A scan that Depaper split or tried to split is in `scan_sources` under a unique storage name. The folder also includes originals from imports skipped by [a workflow](workflows.md) and the saved inputs of [two-sided scans](imports.md#scan-both-sides-in-two-passes). Treat these originals as private. They can include separator sheets, attachments and pages that did not become documents. An export keeps the saved fronts but ends the wait for backs. After a restore, download the fronts from the task and start both passes again.

The export keeps each ZIP file until it finishes copying the snapshot, even if somebody removes the link in the meantime. The server uses a packing number, a checksum and a list of files awaiting removal to manage these ZIP files. Those details stay in the database.

A name can change when documents come and go. `manifest.json` says which file belongs to which document.

## What is not in it

- Tokens for the API, sign-ins and the task history. After an import, programs need new tokens. Depaper creates one finished task per saved scan so that the sender or a superuser can download the original. If the sender is gone, only a superuser can download it. An interrupted split comes back as a failed task. Restoring it does not start another import.
- The mails that Depaper has looked at. After an import, a mail rule can fetch an old mail again.
- Past and pending workflow runs and the flag for schedules awaiting review. The export includes the workflows themselves. Let pending runs finish before you export if you need their results. On restore, Depaper sets the flag for every workflow with a schedule and leaves it off until you [review it](workflows.md#run-a-workflow-on-a-schedule).
- Which mail addresses the users have confirmed.
- The [history](documents.md#history), if it is turned off.
- The search index, the log files, and what the server has learned. It makes them again.
- The settings of the environment, such as `PAPERLESS_SECRET_KEY`. Keep a copy of your `docker-compose.env` or `paperless.conf` too.

## The format

`metadata.json` says who wrote the export:

```json
{
  "version": "0.1.0",
  "depaper": {
    "format": 1,
    "split_manifest": false,
    "data_only": false,
    "no_archive": false,
    "no_thumbnail": false,
    "damaged": [
      {
        "document": 15,
        "file": "original",
        "name": "2024-03-15 Acme Invoice.pdf",
        "sha256": "…"
      }
    ]
  }
}
```

An export without `depaper` is from paperless-ngx. `split_manifest`, `data_only`, `no_archive` and `no_thumbnail` are the options of the call. With the last three, files are missing on purpose. With `data_only`, the records name files that this export did not write. `damaged` names the files whose content was not the one of the database, with the checksum that they have in the export.

For plain backups Depaper writes format 2 when it has original scans to preserve. Otherwise it writes format 1. In formats 2 and 3 the `depaper.installation` record can list the scans in `scan_sources`, with the original name, storage ID, checksum, sender and import result. Keep the files with the records. These formats record whether the task succeeded. They do not distinguish a successful workflow skip from a successful import. After a restore, the task confirms that the original was saved. The importer checks each supplied scan against its checksum before it saves the records.

**Format 3** uses `__crypto__` in `metadata.json` with a fresh 16-byte salt, PBKDF2-HMAC-SHA-256 (one million iterations, 32 bytes), `__cipher__` set to `depaper-aes256-gcm-v1` and an encrypted SHA-256 checksum of the exact main manifest in `__manifest__`. The main manifest covers the checksums of split records. Each protected value has a `__protected__` member bound to its model, record ID and field. Null and empty strings stay unchanged.

The protected fields are the mail password and refresh token, configuration API keys, workflow passwords, webhook address, parameters, body and headers, authenticator data, social account details and public link slugs and bundle paths. Bundle copies use a numeric ID in the export. Document files, arbitrary user text, password hashes and neighboring files fall outside this protection.

`manifest.json` is one array with a record for each object, such as

```json
{ "model": "documents.note", "pk": 1, "fields": { "note": "a note", "document": 1, "user": 2 } }
```

The records have the types and fields of paperless-ngx v3.6.3. IDs are those of the database, and links between records are IDs. Times are in UTC with milliseconds, and amounts are text. The records of documents name their files with `__exported_file_name__`, `__exported_archive_name__` and `__exported_thumbnail_name__`, those of bundles with `__exported_share_link_bundle_name__`. All names are relative to the folder. A thumbnail can be missing although the record names it.

**Compare the checksums when you read an export.** `checksum` and `archive_checksum` of a document are the ones of its files. If they are different, and `damaged` does not name the file, the export was interrupted in its last step.

### What Depaper adds

- **`depaper.installation`** is the first record. It has the version of the format and the last ID of a document, because no later document may get the ID of a deleted one. A program that does not know this type must stop, as v3.6.3 does.
- **`depaper.documentmanifest`**, only with `-sm`: the JSON file of one document, with its checksum. Other files with such names are left over from earlier exports.
- **`depaper`**, a key beside `fields`, has what the fields cannot say:

| Record | Values |
| --- | --- |
| `auth.user` | `is_internal`: nobody can sign in with this account. It is there because objects can belong to it. |
| `documents.document` | `last_version_number`, `mail_layout` for the pages of a mail, `deleted_alone_at` for a version that was in the trash before its document |
| `documents.sharelink` | `first_file` is true when the link always sends the first file. That file and the document have the same ID. Later versions have their own IDs in `fields.document`. |
| `auditlog.logentry` | `document`, `field` and `object_kind` for an entry about a version or a field value |
| `mfa.authenticator` | `last_used_step`: the code of this time must not count twice |

- **`__exported_logo_name__`** in the configuration names the file of the logo.

### The list of the files

A folder export has `depaper-files.sha256` beside the manifest. It has a line with the SHA-256 checksum and the name of each file that Depaper has written into the folder, without the manifest, `metadata.json` and itself. Files of earlier exports stay in the list as long as they are there. `metadata.json` has the checksum of the list in `depaper.files_sha256`.

The form is the one of `sha256sum`. This command finds files of a copy that have changed. **It does not find a missing file.** Only an [import](#import-an-export) into an isolated installation shows that a backup is complete.

```sh
cd /path/to/export && sha256sum --check --ignore-missing --quiet depaper-files.sha256
```

After an export with `-d`, the list still names the files that this export has deleted, so `--ignore-missing` is necessary. The next export leaves them out. A ZIP export has no such list. The import does not read it.

### What is different from paperless-ngx v3.6.3

A test compares each field of an old installation with the export after the takeover. These are different:

| Record | Difference |
| --- | --- |
| `auth.user` | The accounts `consumer` and `AnonymousUser` are there if an old installation had them, see `is_internal` above. |
| `documents.document` of a later version | `modified` is the time when the version was added. `correspondent`, `document_type`, `storage_path`, `archive_serial_number` and `tags` are empty, because they belong to the document. |
| `documents.sharelinkbundle` | A ZIP that failed verification during takeover has status `failed` and an error. It has no exported file, file path, size or build time. The private quarantine copy stays outside the export. |
| Trash fields | `transaction_id` is made from the ID of the document, or of the version that was deleted alone. So it is the same in each export. `restored_at` is always null. Notes, field values and share links have the time of their document. |
| `documents.customfieldinstance`, `documents.documentbarcode`, `documents.savedviewfilterrule`, `mfa.authenticator`, `guardian.*`, `auth.permission`, `contenttypes.contenttype` | Depaper has no IDs for them. They have a new number in each export. |
| `documents.uisettings` | The ID is the one of the user. |
| `documents.workflowtrigger`, `documents.workflowaction` | Each one belongs to one workflow, or to none. |
| `auditlog.logentry` | `object_repr` and `changes_text` are empty. `actor_email`, `additional_data`, `cid`, `remote_port` and `serialized_data` are null. A change of tags has their IDs in `ids`, and a change of a field value has the form of the API. |
| `socialaccount.socialapp`, `socialaccount.socialtoken` | They are missing. The providers are in the settings, and Depaper keeps no tokens of them. |

## How it works

[`export/`](../crates/core/src/export/mod.rs) in the core reads the tables and decides about the files. [`export.rs`](../crates/storage/src/export.rs) in the storage crate writes them.

**One state.** The database gives a view that does not change while others write. The lock of the media folder is taken only for the moment when this view begins, so no file is on its way to another name then. The records are written from this view into a file, together with a list of the files to copy, and the view ends. No stored file is read until then, so this does not take long also in a large archive. Only then the copies begin, which can need hours.

**Files that move or go meanwhile.** The checksum in the database says which file is the right one. If the file is not at its old place anymore, the export asks the database for its new name. A shared lock on `documents/.depaper-archive` says that an export runs. Whoever deletes files of the media folder looks for this lock first, and leaves them if there is one: the files of documents that somebody removed from the trash, and archive files that were made again. Their [notes](database-tables.md) stay in the database, and the server looks every minute whether the export has ended. The lock ends with the process, also after a kill.

**The last export stays.** The folder `.depaper-export` in the target has everything that is not in its place yet. A file with a new name goes to its place as soon as it is complete. A file that replaces another one waits. Each run has a folder of its own in there. At the end, everything is written to the disk, all waiting files get their names, and then `metadata.json` and `manifest.json`. The file `mixed` in this folder exists only during this step. If the next export finds it, it does not believe the old manifest. The folder also has the lock that keeps a second export away from the same target.

**Only files of this run count.** The export remembers each file that it writes: its number on the disk, its size, its times and its checksum. Before a file gets its name, and right after, the export compares the file with this. If only the number or a time has changed, as on some memory sticks and network shares, the checksum decides. If another program has changed or replaced a file, the export stops with an error that names it. The old export stays as it is if this happens before the last step. At the end, the export removes only its own files and empty folders.

**Which old files can go.** Each export into a folder writes the list `depaper-files.sha256`, and publishes it before its metadata. A file with a new name gets it before the export is complete. So the export writes a line into `.depaper-export/placed` first, and does the same for all other files at the beginning of the last step. After a kill, the next export knows the files from there. The notes go away when the new list is in its place. An old file stays in the list until an export finds that it is gone, so a kill during a deletion loses nothing either.

If a thumbnail or the logo is missing in the archive, and the folder has another file with its name, the manifest would name the wrong file. The export deletes this file if an earlier export has written it. Otherwise it gives the file a new name that begins with `kept-`, and the log says so. A ZIP file with the address of a share link always goes away in this case, because nobody else can know this name, and a restore would give the file to everybody with the link.

**Which copies are new.** The size and the time of a file say nothing if its name has another owner now, for example after somebody swapped two titles: two scans can have the same size and the same second. So the export reads the last `manifest.json` first. It believes the size and the time only if the name had the same document and the same checksums there, and compares the content otherwise. This is also so for the first export into a folder of paperless-ngx.

**Memory.** One portion of documents is in the memory at a time, and the list of files is on the disk. The last manifest is read record by record. For the names, 16 bytes for each file are enough, once for the last export and once or twice for this one. The list of the files needs up to three times as much again, for the thumbnails that stay as they are and for the old files in the folder. Only the files that wait for the last step need more, some hundred bytes each.


### How an import works

[`exported/`](../crates/takeover/src/exported/mod.rs) in the takeover crate reads the records, and [`restore.rs`](../crates/core/src/restore.rs) in the core brings the files to their places.

**One place knows the old values.** The records become the tables of paperless-ngx v3.6.3 again, in a temporary SQLite file. The takeover reads this file as it reads an old database. Plain backups can put readable passwords in this file. Keep `PAPERLESS_SCRATCH_DIR` private. Depaper removes the working folder at the end.

**Memory.** The manifest is read record by record, so its size does not matter. The numbers of all records are in the memory, to find a link to a record that is missing.

**Files first, and then the records.** Depaper writes and syncs each file in a group under a temporary name. It saves a [note](database-tables.md) with the file identities and checksums. While holding the media lock it gives each file its final name without replacing an existing file. It then syncs the directories. Only after all groups succeed can the transaction commit the records. It checks the import ID on every note and deletes its notes in the same transaction.

**After an interruption**, keep the backup at its original path and repeat the same command. Some names in the last group may have reached disk and others may be missing. Recovery checks the backup and each destination file against the note. It keeps a file that has changed, even if its length and modification time stayed the same.

An empty installation with originals can also mean that a database volume is missing. When you retry a full import, Depaper checks that every original belongs to the interrupted restore. Ordinary startup still stops if the database appears to be missing. If Depaper still reports a missing database, check the volumes, the backup path and any extra originals before retrying. Keep any unrelated files safe.

**The server beside it.** The import holds a lock in the database, and the server leaves the notes alone as long as somebody has it. The import takes the lock of the media folder only for a few documents at a time. A full restore checks again for documents in the final transaction. It inserts documents and versions without replacing concurrent uploads. The counter for the next document advances only if the transaction succeeds.

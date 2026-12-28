# Exports

`document_exporter` writes all documents and all data of an archive into a folder. It is a backup that you can read without Depaper: the files have the names of the documents, and everything else is JSON.

The first parts are for administrators. The [format](#the-format) and the [last part](#how-it-works) are for people who write programs.

**Depaper cannot read an export back yet.** The import is planned with [#144](https://github.com/stokaro/depaper/issues/144). Until then, also keep a copy of the database and of the media folder. paperless-ngx cannot import an export of Depaper, see [the decision](decisions/exports.md).

## Make a backup

The folder must exist, and it should have nothing else:

```sh
docker compose exec webserver document_exporter ../export
```

The [image](image.md) has a volume for this at `/usr/src/paperless/export`. Call it from cron every night. The server can run meanwhile, and nobody has to wait: imports, searches and changes go on.

- **The export has the state of its start.** A document that arrives a moment later is in the next one.
- **The next call only copies what is new.** It compares the size and the time of the last change. If a name belonged to another document in the last export, it compares the content. With `-c`, it reads the copies and compares their content, which finds a copy that is damaged.
- **The last export stays until the new one is complete.** If the disk is full, if the computer stops, or if a file is missing, the folder still has the old `manifest.json` with all of its files. Only the last step replaces files, and it needs a moment. Before it, the export looks whether it can change all folders. If the computer stops in just this moment, or the disk has an error, the folder can have files of both. The next call finds that out, compares every file and repairs it.
- **Files that nobody needs anymore stay**, for example those of a deleted document. With `-d`, they go. Read [Delete old files](#delete-old-files) first.

Look at the exit code. Cron sends the messages of a command by mail, so send them to somebody who reads them.

| Exit code | Meaning |
| --- | --- |
| 0 | The export is complete. |
| 1 | It is not complete, or something is wrong with a file. The messages say what to do. |
| 2 | An option is wrong, and nothing was done. |

## If something is wrong

| What | What the export does | What to do |
| --- | --- | --- |
| An original or an archive file is missing in the media folder | It copies all others and names each missing file. The last export stays, also its `manifest.json`. The exit code is 1. | Bring the file back, or delete the document. If it was there at the last export, this folder still has it, and the old `manifest.json` has its name. Otherwise look in an older backup. Until then, no new export gets complete. |
| It is missing, but the folder has a good copy from an earlier export | It uses this copy and is complete. The message names the copy, and the exit code is 1. | Copy the file back to its place in the media folder. |
| A file has another content than at its import | The export is complete. It has the file as it is, and `metadata.json` names it. The exit code is 1. A good copy from an earlier export stays. | Bring a good file back, from the export or from an older backup. |
| A thumbnail is missing | The export is complete, with a line in the messages. The exit code is 0. | `document_thumbnails` draws it again. |
| A password was encrypted with another `PAPERLESS_SECRET_KEY` | The export is complete without this password, which is `null` there. The exit code is 1. | Call the command with the key of the server, or enter the password again. |
| The last step failed | The message says that the folder can have files of two exports. The exit code is 1. | Repair the reason, for example the rights of a folder, and call the command again soon. |

The export finds a damaged original only when it reads the file: the first time, or after a change of its size or its time. A program that looks at all files is planned with [#146](https://github.com/stokaro/depaper/issues/146).

## Who can read it

**An export has passwords that everybody can read who gets its files:** those of mail accounts and workflows, keys for other services, and the secrets of authenticator apps. The passwords of users are only there as hashes. Encryption with `--passphrase` is planned with [#213](https://github.com/stokaro/depaper/issues/213), and until then this option is an error.

So all files and folders of an export belong to the user of the server, and nobody else on this computer can read them. A file that another program has written with other rights keeps them until its content changes. The rights do not help on a disk that has none, such as an SMB share, and not against somebody who gets the disk.

## Delete old files

With `-d`, the export deletes everything in the folder that is not a part of it. It does this only after it is complete. A wrong folder could cost you other files, so the command refuses

- a folder with other files and without an export. Call it once without `-d`, or use an empty folder,
- a folder that has the media folder, the data folder, the folder for new documents or the one for removed documents in it, or that is in one of them,
- a folder that has the documents of any archive at any depth, for example through a mount.

An export is a folder with a `metadata.json`, or the `version.json` of an old release, and a `manifest.json` that is a list of records. A ZIP file with an export does not count.

The files of the documents go too if this export does not have them. So `--data-only` with `-d` deletes all of them, `-na` with `-d` the archive files, and `-nt` with `-d` the thumbnails.

It never follows a link: only the link itself goes. It deletes nothing on another disk that is mounted in the folder. Files and folders that systems and sync tools make for themselves stay, such as `lost+found`, `.DS_Store`, `@eaDir` and `.stfolder`.

## Options

`document_exporter [options] <folder>`

| Option | Meaning |
| --- | --- |
| `-c`, `--compare-checksums` | Compare the copies by their content |
| `-cj`, `--compare-json` | Leave a JSON file as it is if nothing in it is new. This helps programs that copy only new files. |
| `-d`, `--delete` | [Delete](#delete-old-files) what is not a part of the export |
| `-f`, `--use-filename-format` | Use the names and folders of the media folder, see [file-names.md](file-names.md) |
| `-na`, `--no-archive` | Leave out the archive files |
| `-nt`, `--no-thumbnail` | Leave out the thumbnails |
| `-p`, `--use-folder-prefix` | Use the folders `originals`, `archive`, `thumbnails` and `json` |
| `-sm`, `--split-manifest` | Write one JSON file for each document, beside the one for all others |
| `--data-only` | Write only the JSON files |
| `--batch-size <number>` | How many documents are read at once, 500 by default |
| `--no-progress-bar` | Do not say how many files are done |

`-z` and the options for a ZIP file are known, but they are an error until [#534](https://github.com/stokaro/depaper/issues/534) brings them.

## Names

By default, a document has the name `<date> <correspondent> <title>` with the ending of its type: `2024-03-15 Acme Invoice.pdf`. Its archive file is `2024-03-15 Acme Invoice-archive.pdf`, its thumbnail `2024-03-15 Acme Invoice-thumbnail.webp`, and with `-sm` its JSON file `2024-03-15 Acme Invoice-manifest.json`.

- Characters that some systems do not allow become `-`, and a long name is cut so that all names of a document fit.
- If two documents have the same name, the second one gets `_01`. This is also so if only the case is different, because `Rent.pdf` and `rent.pdf` are one file on many disks.
- Files of share links for several documents are in `share_link_bundles`, and the logo is in `logo`.

The export keeps each ZIP file until it finishes copying the snapshot, even if somebody removes the link in the meantime. The server uses a packing number, a checksum and a list of files awaiting removal to manage these ZIP files. Those details stay in the database.

A name can change when documents come and go. `manifest.json` says which file belongs to which document.

## What is not in it

- Tokens for the API, sign-ins and the list of tasks. After an import, programs need new tokens.
- The mails that Depaper has looked at. After an import, a mail rule can fetch an old mail again.
- Past and pending workflow runs. The export includes the workflows themselves. Let pending runs finish before you export if you need their results.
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
| `auditlog.logentry` | `document`, `field` and `object_kind` for an entry about a version or a field value |
| `mfa.authenticator` | `last_used_step`: the code of this time must not count twice |

- **`__exported_logo_name__`** in the configuration names the file of the logo.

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

**The last export stays.** The folder `.depaper-export` in the target has everything that is not in its place yet. A file with a new name goes to its place as soon as it is complete. A file that replaces another one waits. At the end, everything is written to the disk, all waiting files get their names, and then `metadata.json` and `manifest.json`. The file `mixed` in this folder exists only during this step. If the next export finds it, it does not believe the old manifest. After a kill, the next export also removes what is left. The folder also has the lock that keeps a second export away from the same target.

**Which copies are new.** The size and the time of a file say nothing if its name has another owner now, for example after somebody swapped two titles: two scans can have the same size and the same second. So the export reads the last `manifest.json` first. It believes the size and the time only if the name had the same document and the same checksums there, and compares the content otherwise. This is also so for the first export into a folder of paperless-ngx.

**Memory.** One portion of documents is in the memory at a time, and the list of files is on the disk. The last manifest is read record by record. For the names, 16 bytes for each file are enough, once for the last export and once or twice for this one.

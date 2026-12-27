# From paperless-ngx to Depaper

**This guide is not complete.** It has the versions, the messages about them, the settings of the broker, Tika and Gotenberg, and the differences in the history, the notes, the duplicates and the changes of many documents. [#74](https://github.com/stokaro/depaper/issues/74) adds the rest. Depaper is in early development, and there is no release yet, so try it with a copy of your data only.

[The record about the takeover](decisions/takeover.md) explains what Depaper does with an old database and how the way back works.

## Before you begin

1. Wait until paperless-ngx has no running and no waiting task. The history of tasks and waiting uploads are not taken over.
2. Stop its containers.
3. Copy the volumes with the data folder, the media folder and the database. This is the way back to exactly this moment.

**A trial with a copy still uses your real mailbox.** The copy has your mail accounts and their rules. Depaper would take the new mails ten minutes after the start at the latest, and delete, move or mark them on the mail server as the rules say. Then your paperless-ngx never gets them. Set `PAPERLESS_EMAIL_TASK_CRON=disable` for the trial, and start no fetch by hand in the copy. If you want to try a rule there, give the account in the copy another mailbox first. `depaper migrate` and the first start say in a warning how many accounts the server is going to read, and each later start says it too.

If you have start scripts in `/custom-cont-init.d`, try them with an empty archive before you change the image. The image of Depaper has another `bash`, and no `apt-get`. [Own scripts](image.md#own-scripts) has the command, and the list of differences. If a script does not work, or if you do not want to look for differences, take [the image on Debian](image.md#the-image-on-debian) for the switch.

Never run paperless-ngx and Depaper at the same time on the same data. Each start and each command of Depaper stops if it notices that the old container runs. Only `depaper old-database report` and `ignore` work then too, because they do not touch its data. It looks for a lock on `celerybeat-schedule.db` in the data folder, which paperless-ngx v3.6.3 keeps open the whole time. So it does not notice the old container in these cases:

- It runs on another computer, or the file system of the data folder has no locks, as some network shares.
- It has another data folder than Depaper, also if both use the same database server or media folder.
- The file is not there, because somebody deleted it while the old container ran, or because the old container keeps its schedule in another place.
- It starts after Depaper. The server of Depaper does not look again while it runs.

`docker ps` on each computer that can reach the data shows it for sure.

**A document that you remove for good keeps its files.** The old tables still name them, and paperless-ngx would miss them after a way back. So the document is gone from Depaper, but its files stay in the media folder until the old data is gone. The same happens to documents that have been in the trash for 30 days. `depaper old-database report` lists these files. After you have removed the old tables or the old database file, the next start of Depaper deletes them. If a document must be gone at once, delete the files in this list by hand, and remember that the old database and your backups have its text too. [The trash](trash.md#beside-an-old-installation) has the details.

Do not change other files in the media folder by hand after the takeover. Depaper cannot tell your new file from one of another program, and does not show it. Upload it as a new document. You can move or copy the whole folder.

## File names

`PAPERLESS_FILENAME_FORMAT` and the storage paths go on working. The first start moves no file. A document that you change can get another name for its files, as in paperless-ngx. A new template or a new name of a storage path moves the files of all its documents, as in paperless-ngx. The deletion of a tag, a correspondent or a document type also gives new names to the files of its documents, and paperless-ngx waits for the next change of each document. [A few templates](file-names.md#differences-from-paperless-ngx) give another name than in paperless-ngx, for example one with `lipsum()`. Look at the log of the first start: it names a mistake in your format, and shows the new form of an old one.

### New names for files

paperless-ngx knows your files by the names that they have at the takeover. So when Depaper gives a file a new name, the old one stays beside it until the old data is gone. Both names lead to the same file, so this needs no space.

If you go back to paperless-ngx:

- It finds its files, with the titles and names of the moment of the takeover.
- It does not know the new names. Its check of the files still ends with success, but its log can name them as files without a document. `depaper old-database report` lists the old and the new name of each file, so run it before you go back. You can delete the new names by hand. **Never delete a file from this list as long as Depaper is your archive.**
- A file has two names, and it is still one file. If paperless-ngx changes its content, both names show the new one.
- It takes the mails again that Depaper has imported and that are still in their folders, because its records of mails are the ones from before the takeover.

On a disk that cannot give a file two names, such as exFAT and many network shares, Depaper moves no file from the takeover until the old data is gone. [file-names.md](file-names.md#beside-an-old-installation) has the details.

## Workflows

**Your workflows come along, and Depaper runs them for new documents and after changes.** The triggers "consumption started", "document added" and "document updated" work, with the actions "assign", "remove" and "move to trash". A new document has the right owner and the right permissions from its first moment. [workflows.md](workflows.md#when-they-run) has the rules.

These parts do not work yet:

- Workflows on a schedule and by hand ([#206](https://github.com/stokaro/depaper/issues/206)).
- Mails and webhooks ([#131](https://github.com/stokaro/depaper/issues/131)), passwords, remote OCR and suggestions ([#207](https://github.com/stokaro/depaper/issues/207)). The other actions of the workflow run, except for "move to trash": it does not run beside an action that is missing.
- "Move to trash" for "consumption started". Depaper imports the file.

The log says at each start how many workflows have such a part, and it names each action that is left out.

**A user who gets documents from a workflow cannot be deleted.** Change the workflow first, or set the account inactive.

## Passwords of mail accounts and workflows

- **Depaper encrypts them with `PAPERLESS_SECRET_KEY`.** This holds for the passwords of mail accounts, and for the passwords and the headers of webhooks in workflows. So keep the key of paperless-ngx, and do not change it later without a reason. After a change, nobody can read these values, and you have to enter them again. The log names the accounts and the workflows.
- **The old data still has them in clear text**, and so does each backup of it. `depaper old-database report` says how many there are.
- **Only users who may change workflows read the passwords and headers of a workflow.** A script with another account gets asterisks.
- **A script that changes the server of an account needs the password.** A request that changes `imap_server`, `imap_port` or `imap_security` must also have the real password, not the asterisks of an answer. Otherwise the answer is 400.

[The record about stored secrets](decisions/stored-secrets.md) has the reasons.

## MariaDB

Depaper takes over a database in MariaDB, and goes on in the same one. The old tables stay as they are.

1. **Look at the version of the server.** `SELECT VERSION();` shows it. Depaper needs [MariaDB 10.11 or later](decisions/database.md#decision). It refuses MySQL and older versions of MariaDB, and nothing changes then. So update an older server first, and check that paperless-ngx works with it. `SELECT @@GLOBAL.sql_mode;` must not have `ANSI_QUOTES` or `NO_BACKSLASH_ESCAPES`: the server does not have them by default, and Depaper cannot make its tables with them. Take them out for the time with Depaper.
2. **Look at the free space of the server.** Depaper cannot see it. In [our measurement](decisions/takeover.md#measurement), the new tables had 1.7 times the size of the old ones.
3. **Do the steps under [Before you begin](#before-you-begin).** The copy of the database volume belongs to them.
4. **Change the image of paperless-ngx to Depaper.** Keep `PAPERLESS_DBENGINE=mariadb`, the other settings of the database, and `PAPERLESS_SECRET_KEY`.
5. **Start, and read the log.** If a long text stops the start, nothing has changed. Depaper needs about twice the size of the text of a document or of a custom field at once, and the setting `max_allowed_packet` of the server limits that. With the default of 16 MiB, this is a text of about 8 MB. The message names the documents, the fields and a value that is large enough. In a compose file, `command: --max-allowed-packet=64M` at the MariaDB service sets it. Start the server again and then Depaper.
6. **Look for new names in the log.** Two objects can have one name in paperless-ngx, for example after you deleted a user who had a tag with the name of another one. Depaper gives the second one its number, for example `Same (11)`, and the log has the old and the new name. Give it another name, or delete it, if you do not need it. If a file name has the name of such an object, the file stays where it is. It gets the new name when its document changes, or with the command [`document_renamer`](file-names.md#all-documents-at-once).

You need no tables for time zones, and you do not have to run `convert_mariadb_uuid`. If a start was interrupted, start again: Depaper begins the takeover again from the old tables.

## Versions

Depaper takes over databases of paperless-ngx **v3.6.0 to v3.6.3**. With another version it changes nothing and says what it found. [This record](decisions/reference-versions.md) has the reasons.

### Older: version 3 before v3.6.0

> ... is from paperless-ngx v3.1: its last change is ...

1. Set the image of the web server to `ghcr.io/paperless-ngx/paperless-ngx:3.6.3` and start it.
2. Wait until the container is healthy. It has brought the database up to date then.
3. Look at a few documents, and stop the container.
4. Set the image to Depaper and start it.

### Older: version 2

> ... is from paperless-ngx v2.20.15 or a version shortly before it: its last change is ...

> ... is from a version of paperless-ngx before v2.20.15: its last change is ...

Version 3 of paperless-ngx accepts only the database of v2.20.15.

1. If some of your documents are encrypted by a very old version, decrypt them with your version of paperless-ngx. Version 3 cannot do it anymore.
2. Set the image to `ghcr.io/paperless-ngx/paperless-ngx:2.20.15` and start it. Wait until the container is healthy, and stop it. Leave this step out if you use this version already.
3. Read [what changes in version 3](https://docs.paperless-ngx.com/migration-v3/), because some settings have new names.
4. Go on with the steps for version 3 above. The first start of v3.6.3 reads all your files, which can take long.

Paperless and Paperless-ng are the programs before paperless-ngx. Their way is the same.

### Newer than v3.6.3

> ... is from a version of paperless-ngx that this version of Depaper does not know: it has the change ...

paperless-ngx cannot bring a database back to an older version. So there are two ways:

- Continue with your version of paperless-ngx until a release of Depaper names it.
- If you updated a short time ago, restore the copy of the volumes from before the update: the database, the data folder and the media folder of the same moment. Everything that came later is missing then.

### Incomplete

> ... is incomplete: ... is missing

An update of paperless-ngx was interrupted, or somebody changed the tables. Start paperless-ngx v3.6.3 once, and then Depaper. If the message stays, restore a backup.

## The message broker

Depaper needs no Redis or Valkey. The service and its settings can stay in the compose file. If no other program uses the broker, you can remove:

- the service, often with the name `broker`, and its volume
- the line `broker` in `depends_on` of the web server
- the settings `PAPERLESS_REDIS`, `PAPERLESS_REDIS_PREFIX`, `PAPERLESS_CHANNELS_BACKEND` and `PAPERLESS_CACHE_BACKEND`

Keep them as long as you may go back to paperless-ngx, because it does not start without a broker.

## Tika and Gotenberg

Depaper reads [office files](imports.md#office-files) and [mails](imports.md#mails) itself. The two services and their settings can stay in the compose file, and Depaper sends nothing to them. If no other program uses them, you can remove:

- the services, often with the names `tika` and `gotenberg`
- their lines in `depends_on` of the web server
- the settings `PAPERLESS_TIKA_ENDPOINT` and `PAPERLESS_TIKA_GOTENBERG_ENDPOINT`

`PAPERLESS_TIKA_ENABLED` still has a meaning: `false` refuses office files. If the setting is not there, paperless-ngx refuses them and Depaper imports them. The log of the takeover says so. Mails are imported with each value.

Depaper imports all types of office files that paperless-ngx imports with the two services, see the table in [imports.md](imports.md#office-files). It also imports [mail files](imports.md#mails), which need the services there too. The documents that you have keep their text and their archive files.

## The consumption folder

The folder and its settings work as before. At the first start, Depaper tries every file in the folder once, also those that failed in paperless-ngx long ago. The log says how many there are. If you do not want this, move them away before the start.

These things are different:

- `PAPERLESS_CONSUMER_DISABLE=false` leaves the folder on. In v3.6.3, each value turns it off, also `false`. If your configuration has `false` and you want no imports from the folder, write `true`.
- Files that are there at the start wait for the stability delay like all others. v3.6.3 imports them at once, also when somebody still writes to them.
- `PAPERLESS_CONSUMER_IGNORE_DIRS` counts only for folders below the consumption folder. In v3.6.3, a folder above it with such a name hides everything.
- Depaper follows no links in the folder.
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

[matching.md](matching.md) explains the rules. For the rule "Automatic", Depaper cannot use what paperless-ngx has learned. It learns from your documents itself, soon after the first start, see [automatic-matching.md](automatic-matching.md).

## The history of documents

Depaper takes the history over and goes on with it. `PAPERLESS_AUDIT_LOG_ENABLED` and the command [`prune_audit_logs`](commands.md) work as before. Some answers are different, also for old entries:

- A name of a tag is there only for somebody who may see the tag now. The others see how many tags are missing. v3.6.3 shows the names to everybody who can read the history. [Who sees what](documents.md#who-sees-what) has the other rules, for example for custom fields and for paths of files. Superusers see everything.
- If several tags of different owners had the same name, nobody knows which one an old entry means. So only superusers see the name in it.
- A new entry about a note names the user who wrote or deleted the note.
- The value of a link has its full text. v3.6.3 shows only `https`.

A script that expects a name in each entry can use the account of a superuser.

## Share links

The links of paperless-ngx keep their addresses and go on working, with two differences:

- **A link works only as long as its creator can open the document.** It stops when the account is deactivated or deleted, or loses the right to see the document. The log of the takeover says how many links this is about. `GET /api/share_links/?link_details=true` as a superuser lists them with the state `creator_without_right`. Give the account the right again, or make a new link.
- **A link for the original shows the newest version** of the document, and not its first file.

[Share links](share-links.md) has all rules.

## Notes on documents

All notes are there after the takeover, also those of a single version. `PUT` and `PATCH` for notes answer with the status 405 instead of 403, because nobody can change a note.

## Duplicates

`duplicate_documents` and the filter `has_duplicates` show a copy in the trash only to its owner. v3.6.3 shows the title of such a copy to everybody with whom the owner had shared it, although these users get 404 for the document itself.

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

## Changes of many documents

`POST /api/documents/bulk_edit/` works as before for scripts, with these differences:

- `set_permissions` without `owner` keeps the owner of each document. v3.6.3 takes it away, and then every user with the permission to view documents can see them. Send `"owner": null` if you want that. A request that has only `owner` works too.
- `modify_custom_fields` with a list of IDs keeps the values of documents that have the field already. v3.6.3 clears them. To clear a value, send an object with `null` for the field.
- A document that the user cannot see gets the same answer as one that does not exist: 400. v3.6.3 answers 403. The same holds for `POST /api/documents/selection_data/`.
- A tag, a correspondent or another object that the user cannot see counts as missing, as in a change of one document.
- `all` needs the field `filters`. Without it, the answer is 400. v3.6.3 takes all documents of the archive then, also when a script writes `filter` by mistake. Send `"filters": {}` if you mean all of them. The same holds for `POST /api/documents/selection_data/`.
- One request has a limit, and v3.6.3 has none. It can write 100,000 tags, fields, permissions and links in all selected documents together, and a link counts twice. The new values can have 32 MiB together. Above the limit, the answer is 400 and names it. Send several requests with fewer documents then. One simple thing works for any number of documents, for example one tag, one correspondent, one field with a short value or with one link, or one user in the permissions.
- A document that has everything already keeps its `modified`. v3.6.3 does the same for one tag or one correspondent, but changes the time after `modify_tags` and `modify_custom_fields`.
- A value that does not fit its field is an error under `non_field_errors`. v3.6.3 has it under `add_custom_fields`.
- The operations are all or nothing. If the server stops during the work, no document has changed, and the task fails.
- The history has the same form as after a change of one document, and no entry for a document that had the value already.
- `run_workflow` answers 400, because Depaper cannot run workflows yet ([#206](https://github.com/stokaro/depaper/issues/206)).
- The older operations of this path, for example `delete`, `rotate` or `merge`, are not there yet ([#189](https://github.com/stokaro/depaper/issues/189)). They answer 400.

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

## Administration

After sign-in an old `/admin/` bookmark opens Settings. Use Users and Groups for account rights and the object's sharing controls for individual grants. Check the takeover report for database identity providers and extra rights to delete objects. Test local administrator access before switching. Keep provider settings separately and verify that your sign-in method is supported before relying on it.

Ask each user to manage their own API token. Deactivate the account if access must stop immediately. Review linked accounts, confirmed addresses, group assignments and authentication methods at the identity provider. Record any database-only provider configuration before the move. There is no editor for it here. Use the history of the individual document to investigate changes. See the [administration decision](decisions/administration.md) for planned tools.

# The trash

A deleted document goes to the trash first. It can come back unchanged, until somebody removes it for good or the server does it after some days. This page has the rules for users and administrators first, and then what a developer needs.

## In the web interface

The page "Trash" lists what this user can restore or remove for good. What was deleted last comes first. Each row shows how many days are left, and on the last one "Less than a day left". A sign opens the file, without a restore. A phone shows the days below the title.

- **Restore**, **Restore all** and **Undo** submit one restore task. After the server accepts it, the work continues when you close the tab. A message says how many entries came back. A single restore also links to the document.
- **Delete for good** asks first, for one document or for the selected ones of the page.
- **Empty the trash** is for all pages. The question says how many documents go, and exactly these go. A document that comes to the trash while the question is open stays there. If somebody has restored one of them in the meantime, the server refuses the request, and the page says so.
- When emptying the trash, the page sends 200 documents at once and shows how far it is. A refused request deletes none of its 200, and the page sends no more. You can open other pages meanwhile. If you close the tab or sign out, the work stops, and the rest stays in the trash. When something goes wrong in the middle, the message says how many documents are gone already.
- If the connection breaks before the answer comes, nobody knows whether the server has done it. The page says this too, and loads the list again. After an error of the server, it loads the list first and then says so. A full disk is different: the server has changed nothing then, and the page says that.
- When the [clean-up is switched off](#settings), the page says so and shows no days.

The page needs `delete_document` and `view_document`. If an administrator takes one of them away while it is open, the buttons go away.

Who does not need the trash can hide it from the navigation, in the settings under "Visible entries". Its address `/trash` still opens it.

## Delete, restore, empty

| Request | What it does |
| --- | --- |
| `DELETE /api/documents/{id}/` | moves the document with all its versions to the trash |
| `POST /api/documents/delete/` with `{"documents": [15, 16]}` | does the same for many documents, all or none of them. A [task](documents.md#many-documents-at-once) does it after the answer. |
| `GET /api/trash/` | lists the trash. `ordering=deleted_at` and `ordering=-deleted_at` sort by the time of the deletion. Only Depaper has these two. `notes` and `custom_fields` are empty here, as in v3.6.3. They come back with the document. |
| `POST /api/trash/` with `{"action": "restore", "documents": [15]}` | brings the documents back before the response |
| `POST /api/trash/restore/` with `{"documents": [15, 16]}` | queues a restore and returns `id` and `task_id` |
| `GET /api/trash/restore/{id}/` | shows the requester the task status and result |
| `POST /api/trash/` with `{"action": "empty", "documents": [15]}` | removes them **for good**. Nobody can undo this. |
| `POST /api/trash/` with `{"action": "empty"}` | removes everything that the user sees in the trash |

- A document in the trash is missing in lists, searches and counts, and its [single-document links](share-links.md) stop working. A finished [bundle](share-links.md#bundles) stays downloadable with its original contents until you delete or rebuild the bundle or remove the document for good. It keeps its number, its tags, notes, values and files, and it still counts as a [duplicate](imports.md#the-same-file-again).
- After a restore, everything is as before, also the time of the last change. If the file of a document is lost or somebody has replaced it, the document comes back too, and shows what each document with a lost file shows.
- A version that was deleted alone is an entry of its own. It goes back to its document. While the document is in the trash too, the version has no entry, and cannot be restored alone. When the document comes back, such a version stays in the trash.
- For the synchronous restore and empty requests, with one wrong ID in the list, or one that is there twice, nothing happens at all. An empty list of documents changes nothing.
- **Without a list, `empty` removes everything.** So a field with another name, such as `document` or `documents[]`, and a field that comes as a file are errors with the answer 400. paperless-ngx v3.6.3 ignores a wrong name and empties the whole trash.

For a queued restore, Depaper checks permissions at submission and when the task runs. Restoration and the task outcome commit together. The task list shows it as `bulk_restore`. The result gives `document_count` and `left_out`, with IDs and reasons for entries that left the trash in the meantime. Losing permission prevents the entire restore.

## Who may do it

Each action needs the global permission `delete_document`, and `view_document` for the list. The rule for the single document is stricter than for a change: the user must be the owner or a superuser. A grant to change the document is not enough. Nobody sees the documents of others in the trash, also not the ones that they have shared.

**A document without an owner belongs to everybody.** Each user with `delete_document` can delete it, sees it in the trash, and can remove it for good, also when somebody else has deleted it. This is the rule of paperless-ngx v3.6.3 too. Give a document an owner if this is not right for it.

The IDs of documents in the trash of others give the answer 403, as in v3.6.3. It says nothing else about them. An ID that is not in the trash gives 400, and it makes no difference whether a document with this ID exists.

## What goes and what stays

When a document goes for good, these go with it:

- all its versions, their texts and their files
- its notes, tags, values of custom fields, grants, share links and the entries of its history
- the links to it in the custom fields of other documents. Each of these documents gets a new time of its last change and an entry in its history, because its values are different now.
- its entry in the [search index](search.md). The files of the index can have its words for five more minutes, and longer while the server does not run.

These stay:

- The record of its import in the list of tasks, with the file name and the values that the upload had, such as the title. It never has the text. If the import of an office file noted words that it could not put on a page, this list goes with the document.
- The ID. No other document ever gets it.
- What the database has not cleaned up yet. SQLite writes zeros over deleted rows, and the file beside the database (`-wal`) can have the old pages until SQLite writes over them. PostgreSQL and MariaDB keep deleted rows until their own clean-up (`VACUUM` and purge) comes by, and the blocks on the disk longer than that.
- Backups and [exports](export.md). Nobody can remove a document from them but you. The next export with `-d` leaves it out.

Permanent removal blocks downloads of affected [bundles](share-links.md#bundles) in the same transaction. The server packs the remaining documents again. Failed bundles stay blocked until an explicit rebuild.

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_EMPTY_TRASH_DELAY` | `30` | The server removes what has been in the trash for more than this number of days, for all users. A value below 1 counts as 1. |
| `PAPERLESS_EMPTY_TRASH_TASK_CRON` | `0 1 * * *` | When it does that, see [regular jobs](settings.md#regular-jobs). `disable` turns it off. Then the trash only grows, until somebody empties it. |
| `PAPERLESS_EMPTY_TRASH_DIR` | none | A folder for the originals of removed documents. Without it, they are deleted. |

Each run is in the list of tasks with the number of removed documents and versions as `deleted_count`, and in the log. When the server starts, the log says how many documents the next run removes, and when. So look at the log after an update from a version that did not empty the trash: documents that have been there for a long time go with the first run.

### A wrong clock

The days count from the time of the deletion to the time of the run, and both come from the clock of the server.

- **The clock was behind:** a small computer without a battery for its clock can start in the year 1970, and what somebody deletes then looks very old when the clock is right. If a time of deletion is before the time when the document was added, or before 2022, the schedule sets it to now, and the days begin again. The log says for how many documents it did this. Depaper cannot see it if a clock was only some weeks behind. And a document that was added and deleted with a clock that was years behind, but still in 2022 or later, goes for good at the first run with the right clock.
- **The clock is ahead:** a run then removes everything that is too old for this clock. **A clock that is ahead by more than the delay empties the whole trash**, and Depaper cannot see that. The line in the log at the start has the date of the next run. If the date is wrong, stop the server before that and correct the clock.

### A folder for removed originals

With `PAPERLESS_EMPTY_TRASH_DIR`, an original moves into this folder instead. The archive file and the thumbnail are deleted, because Depaper can make them again from the original.

- The folder has no folders below it. A file keeps the last part of its name. If a file with this name is there, the new one gets `_01`, `_02` and so on. Depaper never replaces or deletes a file there.
- It can be on another disk. Then Depaper copies the file, writes the copy to the disk, reads it again, and compares its checksum. The old file goes only if the copy is right.
- It must exist, and Depaper must be able to write there. Otherwise the server does not start. Use a folder outside of the media folder, so that nobody takes its files for stored documents.
- If an original cannot move, for example because the folder is full, the original, the archive file and the thumbnail all stay in the media folder. The log names their paths, and the server tries it again.
- Nothing empties this folder. Look at its size from time to time.

The older name `PAPERLESS_TRASH_DIR` works too, and wins if both are set, as in v3.6.3.

## Beside an old installation

After a takeover, the tables of paperless-ngx v3.6.3 stay, so that a [way back](decisions/takeover.md#the-way-back) exists. The old program needs the files that they name. So Depaper asks the old database before it removes a file:

- **The old database names the file:** it stays where it is, also if there is a folder for removed originals. The document is gone from Depaper all the same, and the answer of the API is the usual one. The log has the path, and `depaper old-database report` lists all files that wait.
- **Another file is at this place**, because v3.6.3 has worked in between: it stays, as in [every installation](#only-the-known-file-goes).
- **Nobody can read the old database:** all files stay, and the log says why.

The same is true for a document that was [read again](documents.md#reading-a-document-again): the old archive file and the old thumbnail wait there.

The files that wait go when the old tables are gone, with the next start of the server or the next run of the schedule. So whoever removes a document because nobody may ever read it again has to know: **the file is still there as long as the old data is.** `depaper old-database ignore` does not change that. The record about the takeover has the [reasons](decisions/takeover.md#removed-documents).

## Only the known file goes

A path alone does not say whose file is there. An administrator can have put another file at the place, or the server has got the media folder of another archive, where the paths are the same. So Depaper moves or deletes a file only after it has seen that it is the known one:

- **The number, the size and the time** of the file are the ones that Depaper has noted when it stored the file, or when it looked at it after a takeover.
- **Or the content has the known checksum.** A media folder that somebody has copied to another disk has other numbers, and the files are still the same. Depaper reads the whole file for this.

This holds for the original, the archive file and the thumbnail. One case is different: a new thumbnail takes the place of whatever is there, because its name is fixed and Depaper can draw it again. Depaper notes the checksum of each file that it stores, and after a takeover also of the files for which the old database has none. If there is none all the same, only the number, the size and the time count.

Any other file stays, the log has its path, and Depaper does not look at it again. The same is true for a file at the place of one that Depaper [has marked as lost](decisions/takeover.md#files-that-both-programs-name) before. So if you have changed a file in the media folder by hand, it is still there when its document is gone.

If the first removed document of a run does not have its original at its place, the log also says that this is perhaps **the media folder of another archive**. Then stop the server and correct the setting. The documents of this run are gone from the database, and their files are still in the right media folder. Nobody removes them later, and the log has their paths.

Depaper cannot tell two copies of one archive apart, for example a test system with a copy of the media folder. Never start one with the media folder of the other.

## A stop at any moment

The database and the media folder are two systems, and no transaction covers both. A document without its files is a loss. Files without a document are only a waste of space. So the order never changes:

1. One transaction removes the document with everything that belongs to it, and writes a note about each version into `depaper_unfinished_removals`. The note has the paths of its files, and what Depaper knows of them: the number, the size, the time and the checksum. Until the end of this transaction, nothing has happened, and the document can still come back.
2. The server takes the lock of the media folder. If an [export](export.md#how-it-works) runs, it leaves the files until the export has ended, and looks again every minute. The document can still be in this export. Otherwise it looks at each file. A file stays if anything else knows its name: another document, an import or a [move](file-names.md#a-stop-at-any-moment) that is not finished, or an old database. So does one that is [not the known file](#only-the-known-file-goes). A template can give the name of a removed document to a new one with the same content, so the content alone does not show whose file it is. `Rent.pdf` and `rent.pdf` count as one name, because some disks have only one file for both. If the folder has both, they are two files, and only the one of the removed document goes. If one of them is missing, nobody can say it. Then the file and its note stay, and the server looks again at its next start and with the next run of the schedule.
3. It writes into the note which files are there now, and the name that the original gets in the folder for removed originals.
4. It moves or deletes the original, then the archive file and the thumbnail, and the folders that are empty then.
5. It removes the note. Now nothing is left, also no path with a title.

| The server ends | Then |
| --- | --- |
| before the end of step 1 | the document is still in the trash, with all its files |
| after step 1, 2 or 3 | the document is gone. The next start finds the note and removes the files. |
| during the copy to another disk | the original is still in the media folder. The next start deletes the unfinished copy and begins again. |
| between the copy and the deletion of the old file | the next start finds the copy under the name in the note, compares the checksum, and deletes the old file. No second copy appears. |
| after step 4 | the next start sees that the files are gone, and removes the note. If this was the last document of the archive, the media folder looks as if it is [not mounted](#a-media-folder-that-is-not-mounted). Then the note stays, and each start says so in the log, until the archive has a document again. |

The answer to a request comes after step 5. If another program has the lock of the media folder, it comes after ten seconds, and the server goes on by itself. The document is gone from the database then. A problem with a file is no error of the request. The log names the file, and the server tries it again at its next start and with the next run of the schedule. A run that finds a file missing which nobody has touched writes a warning and does the rest.

If the work on the files of one version cannot end, for example because the database refuses a change of its note, the server goes on with the others. The log has the number of the version and the reason, once in each run, and the note stays. If nobody can remove a file now, because the database or the lock of the media folder is away, the run ends, and all notes stay.

### A media folder that is not mounted

It looks as if all files were gone already. Then the notes would go, and the files would stay for ever when the volume is back. So the server looks first whether it finds the original of any document. If not, all notes stay, and the log names the folder. An archive without any document has nothing to look for, so there the notes wait too.

## Two at once

- **Restore and empty** the same document: one of them is first, and the other one finds the document changed. A restore that comes too late gets the answer 400. An emptying that comes too late leaves the document alone, and `doc_ids` in its answer does not have it. This holds for two requests, two servers, and the schedule.
- **An import finds a duplicate in the trash** while somebody empties it. With `PAPERLESS_CONSUMER_DELETE_DUPLICATES`, the import deletes the new file because the archive has it already. This must not happen when the only other copy is about to go. So the import looks at the document again in the transaction that ends its task, and locks it. If the document is gone, the file becomes a new document.

## For developers

`Trash` in `crates/core/src/trash.rs` has all functions. Nothing else removes a document or the last name of a stored file.

- `trash/entries.rs` has the rule who sees and removes which entry, and the locks.
- `trash/removal.rs` has the rows. **Whoever adds a table with data of documents looks here.** A foreign key can remove the rows, but it does not tell the search index, the history or an open page about it.
- `trash/notes.rs` and `trash/files.rs` have the notes and the files. A new kind of file needs a line in `notes::write`.

The tests: `crates/core/tests/trash.rs` for the rules and for two at once on each database, `trash_files.rs` for the files, `crates/http/tests/trash.rs` for the API, `web/e2e/trash.spec.ts` for the page, `apps/depaper/tests/killed_trash.rs` for a server that is killed at a random moment, again and again, and `apps/depaper/tests/takeover.rs` for the old database.

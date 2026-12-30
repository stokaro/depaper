# The check of the files

Disks fail, and people change files by hand. Nobody notices it before somebody needs the document. So the server compares the media folder with the database once a week, and names each problem. Run the check yourself after a restore, after an upgrade, and after the switch from paperless-ngx.

**It repairs and deletes nothing.** It also leaves the times of the last access as they are, if the files belong to the user of the server.

## Three ways to run it

| Way | Where the problems are | If a document has an error |
| --- | --- | --- |
| **By itself**, on Sunday at 00:30. `PAPERLESS_SANITY_TASK_CRON` sets [another time](settings.md#regular-jobs), and `disable` turns it off | in the log | the task fails, so you see it in the list of tasks |
| **`POST /api/tasks/run/`** with `{"task_type": "sanity_check"}`, only for superusers | in the log | the task succeeds, because you look at its result |
| **`document_sanity_checker`**, see [commands](commands.md) | in a table | the exit code is 0. With `--fail-on-errors`, it is 1 |

The record of a task has the numbers in both cases. They count documents and not problems, so a document with three errors is one: `documents_checked`, `documents_with_errors`, `documents_with_warnings`, `documents_with_information` and `global_warnings`.

The task API shows the report to superusers and to readers with `view_global_statistics`. Anyone else who can see the task sees its status and times. The result is null. A search by result skips the report too, because a failure message can give the same numbers. The server checks the current rights on each request.

```
Level        Document        Problem
error        #15 Rent        the original is missing: /usr/src/paperless/media/documents/originals/0000015.pdf
information  #23 Scan        there is no text, so a search finds only the other fields
warning      (global)        this file belongs to nothing: /usr/src/paperless/media/documents/originals/copy.pdf

1 document has errors, 0 documents have warnings, 1 document has information, and there is 1 global warning; 200 documents checked.
```

The log lists up to 1,000 errors and warnings per run, plus up to 100 documents without text. The command shows all.

If the check itself is not possible, for example because the disk with the media folder is not mounted, the task fails, and the exit code of the command is 1.

If the originals folder exists but all originals are missing, the check looks for another known file, such as a thumbnail or an archive file. If it finds one, it reports the missing originals. If it finds none, it reports the missing disk.

## What it finds

It looks at all documents, their versions, and the documents in the trash.

| Problem | Level | What you can do |
| --- | --- | --- |
| The original is missing or cannot be read | error | Check the mount and permissions, then [verify a separate restore](export.md#if-something-is-wrong). |
| The original has another checksum than at the import | error | Preserve the file. Compare it with a [verified backup](export.md#if-something-is-wrong). |
| The archive file is missing, cannot be read, or has another checksum | error | Restore it, or let Depaper [make it again](documents.md#reading-a-document-again): `document_archiver --overwrite --document 15`. |
| The thumbnail is missing, empty, or cannot be read | error | Let Depaper draw it again: `document_thumbnails --document 15`. |
| The database has an archive file without a checksum, or the other way round | error | The same as for a missing archive file. |
| There is no text | information | Usually nothing. A photo has none. |
| A file belongs to nothing | global warning | Look at it, and move it away or [import](imports.md) it. |
| A file in the folder for bundles belongs to no share link | global warning | The same. The report has only the first four signs of its name, because the whole name could be the public address of a link. |
| A folder cannot be read | global warning | Give the user of the server access to it. |

"It was not there before either" stands behind a missing file that Depaper has [noted as lost](decisions/takeover.md#files-that-both-programs-name) at its start.

These files are not reported, although no document has them:

- the logo, and the files of bundles of share links
- `media.lock`, `.depaper-archive`, and files that are being stored at this moment
- the names that another program or an old installation still needs, see [the trash](trash.md#beside-an-old-installation)
- the folder of `PAPERLESS_EMPTY_TRASH_DIR`, if it is in the media folder
- `.DS_Store`, `.DS_STORE`, `Thumbs.db` and `desktop.ini`
- everything in the folders `@eaDir`, `#recycle`, `.stfolder` and `.stversions`, which network storage and Syncthing make
- the folder `lost+found` of a Linux disk, if the media folder is the disk itself and Depaper cannot look into it

A link in the media folder is a file that belongs to nothing. Depaper follows only a link in place of `documents` or one of the folders in it, and of `logo`.

## Beside the server

You can work while a check runs. It reads one file after the other, takes no lock, and an import does not wait for it. The check keeps one processor and the disk busy:

| Beside a check | SSD | Hard disk |
| --- | --- | --- |
| A document of 2 MB opens in | 4 ms, as always | 0.3 seconds, and 0.03 without a check |
| 20 thumbnails need | 41 ms, and 37 without a check | 0.36 seconds, and 0.21 without a check |

The numbers for the hard disk come from a model, in which each read waits 8 ms for a jump of the disk and gets 150 MB in a second. On the SSD, the check read 210 MB in a second, so an archive with 400 GB would need about half an hour. A hard disk needs longer.

What looks wrong is only a suspicion at first. At the end, the check looks at each of these files again, with the names that the database has then. So a document that somebody imports, changes or deletes meanwhile is no problem.

The limit of `PAPERLESS_WORKER_TIMEOUT` does not count for the check, because a large archive can need hours. When the server stops, the check stops too, and its task has failed. The next one begins from the start. Only one check runs at a time, also with several servers.

## Differences from paperless-ngx v3.6.3

- Depaper does not report files that change during the check, bundles of share links, and the folder for removed originals.
- The record of a task has the numbers also after a run by hand.
- `--fail-on-errors` is new.
- A folder that cannot be read has a warning.

## For developers

`Sanity` in `crates/core/src/sanity.rs` does the work, `apps/depaper/src/sanity.rs` has the command and the job. The last run is the newest row of `depaper_tasks` with the kind `sanity_check` and a `finished_at`. Its `result` has the numbers, or `error_message` alone if the check was not possible.

**Whoever stores a new kind of file in the media folder** adds its names in `own_names` of `sanity/strays.rs`. Otherwise each of these files is a warning. A file on its way needs a note before it gets its name, see [`document/holders.rs`](../crates/core/src/document/holders.rs).

The tests: `crates/core/tests/sanity.rs` for the rules, `apps/depaper/tests/file_check.rs` for the three ways, and `apps/depaper/tests/killed_moves.rs` for a check beside servers that import, move, read again and delete, and that are killed.

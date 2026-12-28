# Takeover of an existing database

Issue: [#18](https://github.com/stokaro/depaper/issues/18). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

The takeover from PostgreSQL (#19), SQLite (#20) and MariaDB (#67) is built, in the crate `depaper-takeover`.

## Public ZIP files

On 2026-12-28 the owner chose quarantine and manual recovery for suspect ZIP files.

In v3.6.3, a ready ZIP can outlive permanent deletion of every member. A membership count cannot prove that the bytes still belong to those documents. Before serving the old address, Depaper matches each file in a private copy to a distinct remaining member by checksum. A member can be in the trash. A pinned version must match that version. A document can match an earlier version because a ZIP is a snapshot. A rebuild while some members were in the trash can account for a subset.

When verification fails, the address stays blocked. Keep a readable ZIP in private storage and leave the old installation intact. An administrator can [review and explicitly rebuild](../migration.md#share-links) the bundle. Automatic rebuilding during takeover could publish documents or versions that nobody chose to share. See [#673](https://github.com/stokaro/depaper/issues/673).

## Decision

At the first start on an existing installation, Depaper reads the old database and writes its own tables next to it (option C). The old tables are only read. The files of the documents stay where they are.

| System | Place of Depaper's tables | Place of the old data |
| --- | --- | --- |
| PostgreSQL | the same database and the default schema of the user, all names start with `depaper_` | unchanged in its tables |
| MariaDB | the same database, all names start with `depaper_` | unchanged in its tables |
| SQLite | `depaper.sqlite3` in the data directory | unchanged in `db.sqlite3` |

Depaper supports the same three systems for the takeover and for daily work, see [database.md](database.md). Nobody has to change the system.

## Options

| Option | Result | Reason |
| --- | --- | --- |
| A: work on the existing tables | rejected | Depaper would depend on tables that it did not design, with other column types on each system. Rules that Depaper needs, such as unique names without an owner, could not be added safely. |
| B: convert the tables in place | rejected | The way back needs a backup. MariaDB cannot undo changes of tables, so an interrupted conversion can leave a database that no program understands. |
| C: write new tables next to the old ones | chosen | The old data stays as it is. An interrupted takeover starts again from unchanged data. |

A schema of its own on PostgreSQL was the alternative to the prefix. It needs the right to create a schema in the database. The reference never needed this right, so some users do not have it. We tried it on PostgreSQL 18: a role that may only create tables in the schema `public` gets `permission denied for database`. The prefix works with this role, and all PostgreSQL tests run with it. A prefix is also the only way that works on MariaDB, where a schema is a database.

## Rules

- **Order.** The takeover is a part of the preparation of the database, and one process does it:
  1. Wait for the setup lock of `depaper-database`.
  2. Check the old database. This step only reads. It looks at the version of the old database, at the free space and at the marks of an earlier start. If something is wrong, Depaper stops with a message, and nothing has changed.
  3. Apply Depaper's migrations.
  4. Write the mark "takeover started" with a new attempt number.
  5. Take the data over.
  6. Write the mark "takeover finished", release the lock and accept requests.

  A second container waits for the lock and then finds a finished takeover. In the image, a step of its own does step 2 before the owner of any file changes, with the function `depaper_takeover::check`. The function `depaper_takeover::prepare` does these steps. Step 2 comes before the first connection to Depaper's own database, because this connection already creates the file `depaper.sqlite3`.
- **Marks.** The marks are in the one row of the table `depaper_installation`. The first start writes this row after the migrations: with the mark "takeover started" if there is an old database, and without a mark if there is none.

  | Row of the installation | Old database | What a start does |
  | --- | --- | --- |
  | missing | none | begins empty |
  | missing | found | begins the takeover |
  | started, not finished | found | empties Depaper's own tables and begins the takeover again |
  | started, not finished | none | stops, and says that the old database must be reachable again |
  | finished | none | goes on, and uses only the files that it [knows](#files-that-both-programs-name) |
  | finished | found | goes on with Depaper's data, and [compares the files](#files-that-both-programs-name) with the old database |
  | no mark, Depaper never had a document, and the folder for originals has files | none | stops, and says that the old database is probably missing |
  | no mark | none | goes on |
  | no mark, Depaper has documents | found | goes on with Depaper's data and writes a warning with the two commands below |
  | no mark, Depaper has no document | found | stops, and names the two commands below |
  | declined | found or not | goes on without reading the old database |

  Depaper empties its tables only in the third case.

  The row can only be there after a start whose migrations have all ended. On MariaDB, an interrupted start can leave the table without some of its columns, and this counts as a missing row. The three commands for old data work only when the tables have the form of this version. Otherwise they say that the server has to start once.

  In the first case, Depaper also stops if the folder for originals contains files. The database is probably not mounted then, or a setting names another one. This holds for all three systems. Unfinished files of Depaper do not count, and neither does a folder `lost+found` that Depaper cannot read.

  A start also stops if the media directory itself is missing, before it writes anything. Otherwise a user who forgot both volumes would get an empty archive, mount the volume with the documents, and go on with an archive that does not know them. For the same reason, an archive that never had a document does not start next to existing originals. The user corrects the volumes, uses an empty media directory, or runs `depaper old-database ignore` to leave these files where they are. "Never" means that Depaper has given no number to a document yet, so an archive whose documents were all deleted still starts.
- **Two archives.** In the two cases without a mark, the installation began empty, and the old database appeared later. For example, a user started Depaper on a new machine and then restored a dump. A user who does nothing loses nothing and keeps what worked before: an archive with documents stays reachable, also when the old tables remain in the same database for years. An archive without documents stops, because the user probably waits for the old one, and new imports would go to the wrong place. The user decides with one of two commands. Each one takes the setup lock, writes a mark and ends. It changes no other row, and the next start of the server acts on the mark.

  | Command | Mark | Effect at the next start |
  | --- | --- | --- |
  | `depaper old-database ignore` | "takeover declined" | Depaper keeps its data and does not look at the old database again. |
  | the same after a finished takeover | none | Depaper does not warn anymore about the documents that only the old database has now, and about the files that are lost now. |
  | `depaper old-database take-over --delete-depaper-data` | "takeover started" | Depaper empties its tables and takes the old data over. |
  | this second command after a finished takeover | none | Nothing. The command refuses and names the second option. |
  | the same with `--delete-changes-since-takeover` | "takeover started" | Depaper takes the old data over again. Everything that changed since the first takeover is lost. |

  Without the option, the second command changes nothing and prints how many documents it would remove from the archive. Their files stay in the media directory, so the user can import them again. It first checks the old database as in step 2, and it also works after `ignore`. After a finished takeover, the message has the number of documents that were added since then. It also warns that files are missing for the old data if Depaper has renamed or deleted them. A second takeover is useful during a trial, when a user goes back to the reference for some days. In all other cases it destroys work, so one option is not enough. Both commands refuse to run between "takeover started" and "takeover finished", because the tables are incomplete then. In a container that does not start, they run with `docker compose run --rm <service> depaper old-database ...`. These are commands and not settings, because a setting that deletes data stays in the compose file and would act again after a backup is restored.
- **Interruption.** On all systems the data moves in portions, and each portion is one transaction. An interrupted takeover has the first mark without the second one. The next start does not have to undo changes of tables, so this works on MariaDB in the same way.
- **Lock and attempt number.** The lock can get lost during a long takeover, for example when the connection breaks. Another process can begin the takeover then, while the first one still runs. Two rules prevent that they mix:
  - Before each portion and before the last mark, the takeover calls `SetupLock::check`. If the lock is gone, it stops without writing.
  - The lock can still get lost after this check. So the mark "takeover started" contains a random attempt number, and a process writes its own number before it empties the tables. Each portion begins its transaction with an `UPDATE` of the installation row `WHERE` the attempt number is its own, and the last mark has the same condition. If the `UPDATE` finds no row, another process has begun, and this one stops. The lock of the row, or of the file on SQLite, makes the new process wait for a portion that is just being written, so the tables are empty when it starts to fill them.
- **Numbers.** Primary keys stay the same. After the takeover, the counters for new numbers start above the highest old number, also above the numbers of deleted documents that the old database still knows.
- **Reading.** The old tables are read with plain statements for each system, only for the takeover. All conversion rules are in the crate `depaper-takeover`. One transaction reads everything, so the result is one state of the old database. [Tables of the database](../database-tables.md#what-the-takeover-leaves-out) says what is not taken over.
- **Check.** Depaper stops before the first change if one of these is true:
  - The old database is not from v3.6.3, or it has a migration that Depaper does not know.
  - A table or a column is missing.
  - A document, tag, correspondent, document type, storage path, saved view or OCR template has an owner that does not exist. An object without an owner is visible to everyone, so Depaper must not remove the owner by itself. The message has the numbers of the objects, at most ten of each kind, and says how a superuser gives them another owner in v3.6.3. We tried this way: the reference starts with such objects, does not repair them, and accepts the change. It cannot show its trash while a document in it has such an owner, so the message also has the request that restores these documents.
  - A share link, a bundle, a mail account, a mail rule, a record of a mail or a task has such an owner, and there is no active superuser. The reference answers 500 to requests about most of these, so nobody can repair them there. With a superuser, the takeover goes on, and the first active one becomes the owner. The two accounts that the reference creates for itself do not count. A superuser may see every object anyway, so nobody sees more than before.
  - The old database has documents, and none of their originals is in the media directory. The volume with the documents is probably missing, or a setting names another folder. If only some originals are missing, the takeover goes on, and the log has their number and the first ten IDs. If the database has no documents, but the folder has originals, the log has a warning too. Depaper looks for the names only and does not read the files.
  - The old container still runs after ten seconds. The reference opens its database only while a request or a task needs it, so a lock on `db.sqlite3` is not enough. But it has a lock on `celerybeat-schedule.db` in the data directory all the time, and on `migration_lock` while it starts. Depaper looks at all three files, on every system. Linux has two kinds of locks that do not see each other, and Depaper looks for both: a new installation of v3.6.3 writes the schedule as an SQLite file, with a lock of `fcntl`. An installation that comes from version 2 keeps its old schedule file in the format of GDBM, with a lock of `flock`.
  - On SQLite, the new file does not fit on the disk. A server does not tell its free space, so the log has the size of the old database there.
  - On MariaDB, the text of a document or a version does not fit into one statement, see [below](#mariadb).
- **Files.** The media directory is not renamed, moved or rewritten during the takeover.
- **Space.** The new tables have the text of each document twice, as it is and folded for searches. So they can need up to twice the space of the old ones, see the measurement below. Depaper never removes the old tables. The migration guide (#74) explains how a user does it.

### MariaDB

The rules above count for MariaDB too, and the takeover changes only rows. These things are different there. We looked at databases that a running v3.6.3 had made with MariaDB 12.3 and 10.6.

- **Two objects can have one name.** On PostgreSQL and SQLite, the database of the reference refuses a second tag with the same name and without an owner. MariaDB has no such rule. If somebody deletes a user who has the tag `Same`, and another tag `Same` has no owner, both stay without one. We saw the same with correspondents, document types and storage paths, and the tables for OCR templates and mail rules have no such rule either. The tables of Depaper allow a name once for each owner. So the first of these objects keeps the name, and each other one gets its number behind it, for example `Same (11)`. If this name is taken too, a second number follows. The log has the old and the new name of each one. The number of the object stays, so its documents, rules and views still find it. No file moves because of the new name.
- **Collations.** Usually MariaDB does not distinguish `Bank` and `bank`, and an administrator can change that for a table. Tables from different times can also have different collations and character sets, and MariaDB refuses to compare such columns. So the takeover compares texts by their exact characters, and it converts them before.
- **UUIDs.** A database from before MariaDB 10.7 stores them as a text of 32 characters, and a newer one has the type `UUID`. Both can be in one database: the command `convert_mariadb_uuid` of the reference changed only the column of the documents, and the four other tables kept their text. We saw this after an update of the server from 10.6 to 10.11. The takeover needs these numbers to see which parts of a document somebody deleted together with it. So it compares them without their hyphens. The command exists in Depaper, does nothing and ends with 0.
- **Time zones.** The tables have times in UTC, and the takeover calculates with them without the time zone of the server. The [comparison](../comparison.md#after-a-takeover) empties the tables for time zones of the server before Depaper starts.
- **One state.** A server can have the level `READ COMMITTED` for all new connections. Then each statement would see another state, so the takeover sets the level `REPEATABLE READ` for itself.
- **Large texts.** MariaDB refuses a statement that is larger than its setting `max_allowed_packet`, 16 MiB by default. Depaper stores a text twice in one statement, so v3.6.3 can have texts that Depaper cannot store. The check finds them before the first change. The message has the numbers of the documents and versions, the size, the limit and the way to change it. The takeover puts rows into one statement only up to 512 KiB, and a larger row goes alone.

## The way back

The old tables stay untouched without a time limit. A user goes back by changing the image name to paperless-ngx v3.6.3 again.

- The reference then shows the state of the moment of the takeover.
- Everybody signs in with the password of that moment. A password that was changed in Depaper is unknown there.
- Documents, versions, tags and settings that were added in Depaper are missing there. A document that got a new version in Depaper has its older ones, and the newest of them counts. Files of new documents remain in the media directory, and the reference does not know them. It gives their numbers to its own new documents.
- Files that Depaper has renamed are there under their old names too, see [new names for files](#new-names-for-files). The reference finds them. It does not know the new names, and they stay in the folder.
- A document that was removed for good in Depaper is still there, with its files. Depaper keeps each file that the old database names, see [removed documents](#removed-documents).

So the way back is complete only as long as nothing changed in Depaper. The migration guide tells users to make a backup before the switch and to test before they add documents. An export of Depaper is no way back, see [exports.md](exports.md).

### Files that both programs name

After a way back, a user can return to Depaper. Then the two programs have two lists of documents and one media directory. Both count on from the same number, so the number 15 means two documents with two owners. We looked at a running v3.6.3 from outside ([#255](https://github.com/stokaro/depaper/issues/255), [#256](https://github.com/stokaro/depaper/issues/256)). This table says what one program can do to the other one, and what a user has to know:

| What | v3.6.3 on the data of Depaper | Depaper after the return |
| --- | --- | --- |
| Thumbnails | It names them after the number only, and replaces or deletes what is in `documents/thumbnails`. | Depaper stores its own in `documents/depaper-thumbnails`, where v3.6.3 writes nothing. A document from the takeover has its old thumbnail until v3.6.3 replaces it. Then it has none, until `document_thumbnails` makes it again. |
| Originals and archive files with a number as the name | It takes a free name such as `0000015_01.pdf`, and replaces nothing. | An import takes only a number whose names are all free. Depaper never replaces a file. A new version has the number of its document and `_v2` at the end, as in v3.6.3. |
| Originals and archive files with a name from a filename format | It renames its files when a title or another value changes, and gives a free name to the next document. So the path of a document from the takeover can be the one of a private document of somebody else. | Depaper sends only a file that it knows, see below. A new file gets no name that a document of the old database has, also if its file is not there. If nobody can read the old database, new files get the default name with a number of their own. |
| Versions | They are files with a number of their own, like documents. | The same as for documents. |
| Interrupted imports | It can use a name that a killed import of Depaper wanted. | A note says which file belongs to the import, and not only its name. Depaper deletes no other file, and none that the old database names. |
| Trash | When v3.6.3 empties it, the files of its own documents go. It can give their names to documents that it still has. | A document that was deleted there is still in Depaper, without its files, or with them if Depaper has given them [other names](#new-names-for-files). When Depaper empties its own trash, it keeps each file that the old database names, see [removed documents](#removed-documents). |
| Logo | It takes another name if a file with this name is there. A new logo deletes its last one. | A new logo never replaces a file. Depaper deletes only a logo that it stored itself, and only if the file is still the one that it noted. The logo of the takeover stays, also if nobody uses it anymore. |
| Share links and packed files | The name of a ZIP file is the random address of its link, so no other link gets it. The administrator can delete a link or its file there. | A [link](../share-links.md) that was deleted there still works in Depaper, for everybody who knows its address. Delete it in both. The same holds for a bundle. Depaper gives the new ZIP file of an old bundle another name. Permanent deletion blocks the old download in Depaper. The old installation keeps its file and could still publish it after a rollback. |
| Search index | `index` in the data directory | `depaper-search` in the data directory. Each program finds only its own documents. |
| Waiting uploads | It does not know `depaper-imports` in the data directory. | The imports go on after the return. A second takeover removes the imports from the database. Their files stay in the folder, and the log of each start has their number and their size. [Imports](../imports.md#the-file-after-a-failure) says how to upload them again. |
| Marks | It does not know `.depaper-archive`, which Depaper puts into `documents`, into `originals`, `archive`, `thumbnails`, `depaper-thumbnails` and `share_link_bundles` there, and into `logo`. Nobody has tried what the check of the files in v3.6.3 says about it. | Each start writes the files that are missing. They keep a [consumption folder](../imports.md#where-the-folder-can-be) from leading there. |
| Locks | Both use `media.lock`, so they do not write a file at the same moment. | The same. This does not make it safe to run both at once. |
| Rights and owners | The administrator makes a document private there. | Depaper still has the rights of the takeover, so everybody who could see the document before still sees it. Change the rights in Depaper too, or take the data over again. |
| Accounts, passwords, tokens and authenticator apps | They are in separate tables after the takeover. | An account or a token that was closed in one program still works in the other one. An app that was set up in one is not known in the other one. Change it in both. |
| Sessions | It does not know the sessions of Depaper. Both use a cookie with the same name, so a new sign-in ends the use of the old session in this browser. | A session of Depaper that nobody ended still works in a browser that has its cookie. |
| Links with a number | `/documents/15/` opens the document of the running program. | The same. The rights count in both. |

**What Depaper sends.** A path does not say whose file is there. So Depaper has a note about each file: its number, its size and the time of its last change, as the file system gives them, and a checksum of the content. A new name changes none of these. A file is the right one in two cases only:

- Its number, its size and its time are the known ones. Then nobody has to read it.
- Its content has the known checksum. The new number, size and time get into the note, so the next request does not read the file again.

Equal content shows nobody anything new, so it does not matter which program wrote the file. The old database is no proof. It can be older or newer than the media directory, and v3.6.3 can have used the media directory with another database, which Depaper never sees. Everything else is refused: the API answers as for a missing file, the log has the path, and Depaper does not touch what is there.

This check counts after a takeover, and also when Depaper began with an empty archive beside an old installation. It makes no difference whether the user has run `depaper old-database ignore` then.

Depaper loads a thumbnail into the memory and compares it before the answer begins, because v3.6.3 writes over a thumbnail in place. It reads other files while the client receives them.

The checksums of originals and of most archive files come from the old database. The takeover reads the thumbnails, and archive files without a checksum, and notes their checksums. At that moment the media directory and the old database belong together. An import notes all of it for its own files.

This has a price: if v3.6.3 processes a document again, it makes a new archive file and a new thumbnail, and Depaper sends neither. The original is still there, and [`document_archiver`](../commands.md) makes both again in Depaper. A second takeover also takes them over.

**Files that somebody changes by hand.** v3.6.3 sends what is at the path. So does Depaper in an installation that has never seen an old database, because nobody else writes there. After a takeover, or beside an old installation, Depaper cannot tell a user who changes a file from v3.6.3 that replaces it, and refuses both. The message in the log names both reasons. The user can put the known file back, or upload the changed one as a new document.

**The same document.** The old database says where v3.6.3 has moved a file, and which documents only v3.6.3 has. For this, Depaper has to know which document is the same. A number alone does not say it: a new or a restored database of v3.6.3 gives the numbers again. A number means the same document only if the time when it was added is the same in both databases, to the millisecond. We looked at 40 steps with a running v3.6.3, each with SQLite and with PostgreSQL: uploads, changes of values, notes, edits of pages, new versions, merging, new processing, trash, restarts and the regular tasks. None of them changed this time, and the API ignores a new value for it. An export and an import of v3.6.3 keep only its milliseconds.

**The comparison at the start.** After a takeover, Depaper reads the numbers, times and paths of all documents in the old database, and not their texts. If v3.6.3 has worked since the last start, it also looks at every file, with one question to the file system for each. Otherwise it looks only at files that were lost before, and at files that have another path in the old database.

| What the start finds | What Depaper does |
| --- | --- |
| the right file at the path that Depaper has | uses it |
| the right file at the path that the old database has for the same document | uses the new path, see below for equal files |
| the right file only at another name that Depaper has noted for it | uses this one |
| another file, a folder, a link, or a thumbnail without content | counts it as lost |
| nothing | counts it as lost |

The path of a lost file can be the new path of another document. Then the lost document gives the path up and gets a free one, usually its number. So only the deleted one of three documents with the same title is lost, although v3.6.3 gives new names to the other two.

Two documents can have the same content, and somebody can have copied the files, so that only the content is left to compare. Then a document does not get a new path if another document has its right file there.

Beside an old installation without a takeover, the two programs have separate documents. Then Depaper looks only for its own files at their own places.

A long comparison says at its beginning how many files it looks at, and how far it is every ten seconds. The port is closed until the end. The results are written after each 1000 documents, so a start that somebody stops goes on where it was.

The path that v3.6.3 gives to a document can contain a title that the readers in Depaper do not know. So a download never has such a path as its name, also not with `follow_formatting`, and the technical details of a document do not show it.

**Before Depaper moves, replaces or deletes a file** of a document from the takeover, it must ask the old database whether another document has this path now. The [trash](#removed-documents) and the clean-up after an interrupted import do this. So does the [move to a new name](#new-names-for-files).

**Without the old database.** An administrator can remove the old data after the takeover. The database can also be damaged, locked or changed. Then nobody can say where a file is now, and the first start without it looks at every file. A file that v3.6.3 renamed counts as lost. The log says that the old data is gone, or why Depaper cannot read it, and what follows from it. When the old data is readable again, the next start finds the renamed files. If the old data is gone, later starts look only at files that were lost before.

Depaper sees that v3.6.3 has worked at three things: `db.sqlite3` and `celerybeat-schedule.db` in the data directory, and the folder `documents/thumbnails`. Each run of v3.6.3 changes the second one, on every system. If v3.6.3 worked with another data directory, the start can miss it. Then the first request for a replaced file finds it out, and the next start names it.

**When every original is gone,** the start does not mark anything as lost and stops, because the [media folder is probably missing](../imports.md#a-media-folder-without-the-documents).

**The cost.** We measured starts with 100,000 documents of 10,000 characters each, on a busy server with 2 processors for Depaper. The old SQLite file had 1 GB. The numbers are what the program read, and the time until it accepted requests:

| Start | SQLite | PostgreSQL |
| --- | --- | --- |
| without the comparison | 7 MB, 0.6 to 0.9 seconds | 0.5 seconds |
| nothing has changed | 30 MB, 1.4 seconds | 0.7 to 2.1 seconds |
| v3.6.3 has worked, and no file has changed | 63 MB, 3.2 seconds | 2.9 seconds |
| v3.6.3 has given a new name to every document | 120 MB, 7 seconds | 15 seconds |
| the first one without the old data | 55 MB, 3.2 seconds | 2.2 seconds |
| each later one without the old data | 6 MB, 0.5 seconds | 0.5 seconds |
| every file has a new number, because somebody copied the media directory | 109 MB and all files, 11 seconds | 22 seconds and all files |
| the same after a start that was killed 4 seconds after it began to look | 88 MB, 9 seconds | 14 seconds |

The files of this test were very small. With real ones, a start after a copy takes as long as it takes to read the whole archive once.

At the end of the takeover, Depaper needs time for its notes about the files. For 100,000 documents on the same server, this took 6 seconds with SQLite and 5 seconds with PostgreSQL. With thumbnails of 20 KB each, 2 GB together, it took 6 seconds with SQLite. These files were still in the memory of the server. From a slow disk, add the time to read all thumbnails once.

**Lost files.** Each start writes a warning with their number and the first ten IDs, until the administrator runs `depaper old-database ignore`. Documents whose lost files have no note at all get a message of their own, because v3.6.3 is probably not the reason. `depaper old-database report` prints the complete list: each lost file with its path, also the old one if another document has that place now, and the numbers of all documents that only the old database has. It changes nothing. The administrator can bring a file back:

- Put it at the path that the report names, for example from a backup, and start Depaper again. The time of the file does not matter.
- Upload a copy of the original. It becomes a new document. A document without its file does not count as a duplicate, so this also works with `PAPERLESS_CONSUMER_DELETE_DUPLICATES`.

**Documents that only v3.6.3 has.** Depaper does not take them over by itself, because it cannot know which of two changed documents is right. Each start writes a warning with their number and the first ten IDs. A document of v3.6.3 with the number of another document in Depaper is one of them.

The administrator has three ways:

1. Keep the data of Depaper and add the documents. Start v3.6.3 again, download the documents, start Depaper and upload them. Their tags and other values have to be set again. Then run `depaper old-database ignore`.
2. Use the data of v3.6.3. Run `depaper old-database take-over --delete-depaper-data --delete-changes-since-takeover` and start Depaper. The documents, files and rights are those of v3.6.3 then. Everything that was made in Depaper since the takeover is gone from the archive: added documents, changed values, new users, waiting imports. The files of the added documents stay in the media directory under their numbers, and those of waiting imports in `depaper-imports`, so a user can upload them again.
3. Do without them. Run `depaper old-database ignore`.

The second way also ends the loss of files, because the documents are those of v3.6.3 then. The third one ends both warnings, and the files stay lost. A document that is added later, or a file that is lost later, is reported again.

**Limits.**

- Do not run both programs at once. Depaper reads the old database at its start and not later. If a program writes over an original or an archive file in place while a client receives it, the client gets the new bytes. v3.6.3 does this only while it works.
- Depaper cannot check its files if it does not know of an old installation: it began with an empty archive, and v3.6.3 uses the same media directory with a database and a data directory that Depaper never sees. v3.6.3 takes free names for new files, so this needs somebody who writes over the files.
- Some administrators remove the old data, put it back later from a backup, use v3.6.3, and remove it again before the next start of Depaper. This start sees it only if v3.6.3 added or deleted a document or a version meanwhile. Otherwise only the server finds a replaced file, when somebody asks for it.
- A file that somebody changed by hand before the takeover is known by its number, size and time only, because the checksum in the old database is another one. Depaper sends it until somebody copies the media directory. Then it is lost.
- Some network file systems give a file another number after a restart, or each time. Then Depaper reads a file again at the first request, or at each one.
- An installation that a development version of Depaper made has no notes about its thumbnails and about archive files without a checksum. After a takeover, or beside an old installation, they count as lost until `document_archiver` and `document_thumbnails` make them again. A second takeover brings those of v3.6.3 back.

### Removed documents

[The trash](../trash.md) is the only function that deletes an original. A user empties it, or the schedule does it after 30 days, without any action. The way back to v3.6.3 must not get worse by this. So these are the rules after a takeover, and beside an old installation:

1. **A file that the old database names stays where it is.** It does not matter which document of the old database names it, and it is not moved into the folder for removed originals either. This counts for originals, archive files and the thumbnails in `documents/thumbnails`. A thumbnail belongs to the document of the old database with the same number.
2. **Another file at the place stays too.** Depaper deletes only the file that it knows, by its number, size and time or by its checksum, as for a [download](#files-that-both-programs-name). A file that nobody knows stays for good, and the log has its path. This is the rule of [every installation](../trash.md#only-the-known-file-goes), also of one without an old database.
3. **If nobody can read the old database, every file stays**, until somebody can.

The document is gone from Depaper in each case: its row, its text, its notes, its history and its entry in the search index. The API gives the usual answer, because its contract has no field for a file that stays. The old tables have the document with its text anyway, so the file is not the only thing that is left.

The files wait for the end of the old data. The note in `depaper_unfinished_removals` stays with them. It has only what the work needs: the folder, the path, the number, the size and the time of each file and its checksum. The path of an installation with a filename format can contain a title. When an administrator has removed the old tables or the old `db.sqlite3`, the next start of the server or the next run of the schedule deletes the files, and the notes go with them.

`depaper old-database report` lists the files that wait, and each run says in the log how many documents they belong to. An administrator who has to destroy a document at once does this: remove the old data, and with it the way back, or delete the files by hand that the report names. A missing file is no problem for the next run.

What this does not cover: if v3.6.3 has renamed a file of the document since the takeover, the old database names the new path and Depaper the old one. The start [finds this out](#files-that-both-programs-name) and uses the new path. If the document goes for good before the next start, the file at the new path stays, and nobody deletes it later. Too much is left then, and never too little.

Other ways that we did not take:

- To delete the files and to warn before. The schedule has nobody who reads a warning, and a user who empties the trash is often not the administrator who may need the way back.
- To move the files into a folder beside the media folder. v3.6.3 would not find them there, and somebody would have to put them back by hand.
- To refuse to empty the trash as long as there is an old database. Then the trash only grows, and a user cannot remove a document from the archive at all.

The owner asked on 2026-12-24 to work through the backlog. This part follows the recommendation of [#141](https://github.com/stokaro/depaper/issues/141) and the rules of this record, and the owner gives feedback after a test of the whole result.

### New names for files

Depaper gives a file a new name when its document changes ([#140](https://github.com/stokaro/depaper/issues/140)), and the reference must still find it. So the file gets the new name beside the old one, and the old one stays as long as the old database names it. The table `depaper_unfinished_moves` has these old names.

- **The comparison at the start keeps the name of Depaper.** It sees that the file with the known number is at its own path, and that the path of the old database is a name that Depaper has left behind. Without this rule, each start would take all moves back.
- **If the reference has renamed the file in between,** it renamed only its own name. Depaper keeps its name, and also notes the new one of the reference.
- **In a copy of the media folder, the two names can be two files,** and the known numbers are gone. Then the name of the reference comes first, as for all copies, because the other place could belong to another document with the same content. Depaper notes its own former name. Without that, this file would stay on the disk after somebody has deleted the document for good, and nobody would know it. The same happens at each further way back.
- **If the reference has deleted the document,** its name is gone, and Depaper still has the file under its own one. Depaper does not delete it, because it can be the last file, and the old database can also be another one. The log names these documents once after each work of the reference, and the report always.
- **If the reference has given the name of Depaper to a new document,** the file there is not the known one. Depaper goes back to the name of the reference, and does not note the other one.
- **If the file system cannot give a file two names,** nothing from the takeover moves until the old data is gone. The alternatives are a copy, which doubles the archive and lets the two programs see different files, and a move, which takes the file away from the reference.
- **When the old data is gone,** the next start or the next hour takes the old names away, and works off the documents that have waited.
- **A second takeover** with `depaper old-database take-over --delete-depaper-data` takes the new names away first, because afterward nobody knows them. A name goes only if the same file is there under a name of the old database. The log has the others.
- `depaper old-database report` lists the files with two names.

If a file of the reference changes in place, both names show the change, because it is one file. The reference does this only when it works, and then the comparison finds it as before.

## Versions

Depaper reads databases with the tables of v3.6.3. It stops at any other version and changes nothing. [The record about the versions](reference-versions.md) has the list, the reasons and the way to a newer version.

## Measurement

Program: `crates/takeover/examples/measure_takeover.rs`. It fills a database of the reference with 100,000 synthetic documents that have 3,000 characters of text each, 300,000 tags on documents, 200,000 field values, 500,000 history entries, 100,000 task records and 20,000 notes, and takes it over.

| Documents | System | Time | Old tables | New tables |
| --- | --- | --- | --- | --- |
| 20,000 | SQLite | 2.5 s | 131 MB | 181 MB |
| 100,000 | SQLite | 13.3 s | 659 MB | 987 MB |
| 20,000 | PostgreSQL 18 | 2.4 s | 83 MB | 73 MB |
| 100,000 | PostgreSQL 18 | 11.0 s | 391 MB | 348 MB |

PostgreSQL compresses long texts, and the synthetic ones repeat the same sentences. With random words, a table with 100,000 texts and their folded form had 604 MB, and 305 MB without this form.

Conditions: 2026-12-23, a Mac with ARM processor, Depaper in a container with one processor and 1 GB of memory without swap. PostgreSQL ran in another container without limits and with its data in memory. Two values are from the day before, without the folded texts: the process of Depaper used 86 MB of memory at most, measured with 100,000 documents on macOS, and the takeover of 100,000 documents took 97 seconds when the server was on another computer in the network.

We measured again on 2026-12-26, with MariaDB too. This was another computer, so compare these numbers only with each other:

| Documents | System | Time | Old tables | New tables |
| --- | --- | --- | --- | --- |
| 10,000 | SQLite | 2.4 s | 66 MB | 82 MB |
| 10,000 | PostgreSQL 18 | 3.3 s | 44 MB | 46 MB |
| 10,000 | MariaDB 12.3 | 4.4 s | not known | not known |
| 100,000 | SQLite | 25.4 s | 659 MB | 1005 MB |
| 100,000 | PostgreSQL 18 | 27.6 s | 391 MB | 421 MB |
| 100,000 | MariaDB 12.3 | 41.2 s | 693 MB | 1180 MB |

Conditions: a Linux server with x86-64 processors that others used too, Depaper in a container with one processor and 1 GB of memory without swap, and the database servers in other containers without limits and with their data in memory. The times for 10,000 documents are the best of three runs, and the others are from one run. MariaDB counts the size of its tables only now and then, so its numbers right after a small takeover were wrong. For the same reason, the size of the database in the log of a start can be too low.

A database of a real installation has other sizes. The check of the free space on SQLite asks for the size of the old database and of all texts, and a tenth more.

## What this makes harder

- The first start takes time and space for the second copy. The log shows the progress.
- Changes that the reference writes after the takeover are not seen, apart from new names of files. The two programs must not run on the same data at the same time. Each start and each command of Depaper looks for the lock of the old container on `celerybeat-schedule.db` in the data directory, and stops with a message. Only `depaper old-database report` and `ignore` do not, because they only read the old data, and a user needs the report while v3.6.3 runs. No other file in the data directory has a lock while v3.6.3 is idle, so there is no second sign. Depaper does not notice an old container on another computer, one that starts later, one with another data directory, one whose schedule file was deleted or is in another place, or any on a file system without locks. [migration.md](../migration.md) tells the user.
- The old database has another path for each document whose files Depaper has renamed. The comparison knows both names, see [new names for files](#new-names-for-files).

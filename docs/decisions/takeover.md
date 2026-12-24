# Takeover of an existing database

Issue: [#18](https://github.com/stokaro/depaper/issues/18). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

The takeover from PostgreSQL (#19) and SQLite (#20) is built, in the crate `depaper-takeover`. MariaDB comes with #67. Until then, Depaper stops with a message when it finds the data of the reference in a MariaDB database.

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
  | finished | found or not | goes on without reading the old database |
  | no mark, Depaper never had a document, and the folder for originals has files | none | stops, and says that the old database is probably missing |
  | no mark | none | goes on |
  | no mark, Depaper has documents | found | goes on with Depaper's data and writes a warning with the two commands below |
  | no mark, Depaper has no document | found | stops, and names the two commands below |
  | declined | found or not | goes on without reading the old database |

  Depaper empties its tables only in the third case.

  In the first case, Depaper also stops if the folder for originals contains files. The database is probably not mounted then, or a setting names another one. This holds for all three systems. Unfinished files of Depaper do not count, and neither does a folder `lost+found` that Depaper cannot read.

  A start also stops if the media directory itself is missing, before it writes anything. Otherwise a user who forgot both volumes would get an empty archive, mount the volume with the documents, and go on with an archive that does not know them. For the same reason, an archive that never had a document does not start next to existing originals. The user corrects the volumes, uses an empty media directory, or runs `depaper old-database ignore` to leave these files where they are. "Never" means that Depaper has given no number to a document yet, so an archive whose documents were all deleted still starts.
- **Two archives.** In the two cases without a mark, the installation began empty, and the old database appeared later. For example, a user started Depaper on a new machine and then restored a dump. A user who does nothing loses nothing and keeps what worked before: an archive with documents stays reachable, also when the old tables remain in the same database for years. An archive without documents stops, because the user probably waits for the old one, and new imports would go to the wrong place. The user decides with one of two commands. Each one takes the setup lock, writes a mark and ends. It changes no other row, and the next start of the server acts on the mark.

  | Command | Mark | Effect at the next start |
  | --- | --- | --- |
  | `depaper old-database ignore` | "takeover declined" | Depaper keeps its data and does not look at the old database again. |
  | `depaper old-database take-over --delete-depaper-data` | "takeover started" | Depaper empties its tables and takes the old data over. |
  | the same after a finished takeover | none | Nothing. The command refuses and names the second option. |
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
- **Files.** The media directory is not renamed, moved or rewritten during the takeover.
- **Space.** The new tables have the text of each document twice, as it is and folded for searches. So they can need up to twice the space of the old ones, see the measurement below. Depaper never removes the old tables. The migration guide (#74) explains how a user does it.

## The way back

The old tables stay untouched without a time limit. A user goes back by changing the image name to paperless-ngx v3.6.3 again.

- The reference then shows the state of the moment of the takeover.
- Everybody signs in with the password of that moment. A password that was changed in Depaper is unknown there.
- Documents, tags and settings that were added in Depaper are missing there. Files of new documents remain in the media directory, and the reference does not know them. It gives their numbers to its own new documents. In a test with v3.6.3 it replaced the thumbnails of these numbers, but no original.
- Files that Depaper renamed or deleted after the takeover are missing for the reference. This also happens without an action of the user, when the trash is emptied by the schedule.

So the way back is complete only as long as nothing changed in Depaper. The migration guide tells users to make a backup before the switch and to test before they add documents. An export of Depaper is no way back, see [exports.md](exports.md).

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

A database of a real installation has other sizes. The check of the free space on SQLite asks for the size of the old database and of all texts, and a tenth more.

## What this makes harder

- The first start takes time and space for the second copy. The log shows the progress.
- Changes that the reference writes after the takeover are not seen. The two programs must not run on the same data at the same time. Each start and each command of Depaper looks for the lock of the old container on `celerybeat-schedule.db` in the data directory, and stops with a message. No other file in the data directory has a lock while v3.6.3 is idle, so there is no second sign. Depaper does not notice an old container on another computer, one that starts later, one with another data directory, one whose schedule file was deleted or is in another place, or any on a file system without locks. [migration.md](../migration.md) tells the user.

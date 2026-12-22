# Takeover of an existing database

Issue: [#18](https://github.com/stokaro/depaper/issues/18). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

This is a plan. The takeover is built with #19 (PostgreSQL), #20 (SQLite) and #67 (MariaDB).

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
  4. Write the mark "takeover started".
  5. Take the data over.
  6. Write the mark "takeover finished", release the lock and accept requests.

  A second container waits for the lock and then finds a finished takeover. In the code, step 2 comes in `depaper_database::prepare` between the lock and the first connection, because the first connection already creates the file `depaper.sqlite3`.
- **Marks.** The marks are in the one row of the table `depaper_installation`. The first start writes this row after the migrations: with the mark "takeover started" if there is an old database, and without a mark if there is none.

  | Row of the installation | Old database | What a start does |
  | --- | --- | --- |
  | missing | none | begins empty |
  | missing | found | begins the takeover |
  | started, not finished | found | empties Depaper's own tables and begins the takeover again |
  | started, not finished | none | stops with a message |
  | finished | found or not | goes on without reading the old database |
  | no mark | none | goes on |
  | no mark | found | stops with a message |

  Depaper empties its tables only in the third case. In the last case the installation began empty, and the old database appeared later, for example because a volume was not mounted at the first start. Depaper can already contain new documents then, so the user has to decide which data stays.
- **Interruption.** On all systems the data moves in portions, and each portion is one transaction. An interrupted takeover has the first mark without the second one. The next start does not have to undo changes of tables, so this works on MariaDB in the same way.
- **Lock.** The lock can get lost during a long takeover, for example when the connection breaks. Before each portion and before the last mark, the takeover calls `SetupLock::check`. If the lock is gone, it stops without writing. The next start begins the takeover again.
- **Numbers.** Primary keys stay the same. After the takeover, the counters for new numbers start above the highest old number, also above the numbers of deleted documents that the old database still knows.
- **Reading.** The old tables are read with plain statements for each system, only for the takeover. All conversion rules are in the crate `depaper-takeover`.
- **Files.** The media directory is not renamed, moved or rewritten during the takeover.
- **Space.** The new tables need about as much space as the old ones. Depaper never removes the old tables. The migration guide (#74) explains how a user does it.

## The way back

The old tables stay untouched without a time limit. A user goes back by changing the image name to paperless-ngx v3.6.3 again.

- The reference then shows the state of the moment of the takeover.
- Documents, tags and settings that were added in Depaper are missing there. Files of new documents remain in the media directory, and the reference does not know them.
- Files that Depaper renamed or deleted after the takeover are missing for the reference. This also happens without an action of the user, when the trash is emptied by the schedule.

So the way back is complete only as long as nothing changed in Depaper. The migration guide tells users to make a backup before the switch and to test before they add documents. Whether the reference must also be able to import an export of Depaper is decided in #145. Until then, Depaper makes no promise for this route.

## Versions

The first release reads databases of v3.6.3. It stops at any other version and changes nothing. #73 decides about older versions and about later versions of the reference.

## What this makes harder

- The first start takes time and space for the second copy. The log shows the progress.
- Changes that the reference writes after the takeover are not seen. The two programs must not run on the same data at the same time.

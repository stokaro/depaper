# Database systems, access layer and migrations

Issue: [#15](https://github.com/stokaro/depaper/issues/15). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue. The owner also decided that migrations use [Ptah](https://github.com/stokaro/ptah).

## Decision

| System | Oldest supported version | Tested in CI |
| --- | --- | --- |
| SQLite | the version inside the program, now 3.54 | that version |
| PostgreSQL | 14 | 14 and 18 |
| MariaDB | 10.11 | 10.11 and 12.3 |

A server with an older version is refused at the start. MySQL is refused too.

Queries are written once with the query builder `sea-query`. The driver is `sqlx`. The crate `depaper-database` connects both and hides which system is in use. One schema file describes the tables of all systems, and Ptah applies versioned SQL migrations.

## Systems

| Option | Result | Reason |
| --- | --- | --- |
| A: SQLite and PostgreSQL | rejected | Users of MariaDB would have to convert their data. |
| B: SQLite, PostgreSQL and MariaDB | chosen | No user has to change anything. The access layer keeps the cost small: the queries of the measurement below have the same source for all three systems. |

## Access layer

| Option | Result | Reason |
| --- | --- | --- |
| Library with checked SQL text (`sqlx` macros) | rejected | Each statement exists three times. The check during the build needs a database, or saved data about each statement. A list with optional filters cannot be a fixed text. |
| Query builder (`sea-query` with `sqlx`) | chosen | Filters, permission rules and nested field queries are values that a function returns and combines. Values are always bound, never written into the text. |
| Object mapper (`sea-orm`, `diesel`) | rejected | It adds its own models and relations on top of the same builder or, with Diesel, a type for each system that makes a common query hard. Depaper needs few of its functions. |

The layer has five operations: `fetch_all`, `fetch_optional`, `fetch_one`, `execute` and `insert`. It removes the differences that we found between the systems:

| Difference | Rule in the layer |
| --- | --- |
| SQLite has one writer. A transaction that reads first and writes later fails when another one was faster. | Each transaction takes the write lock at its start and waits up to 30 seconds. |
| MariaDB uses REPEATABLE READ by default, and simultaneous changes of one row fail or read old values. | Each connection uses READ COMMITTED, like PostgreSQL. |
| MariaDB can cut values that are too long. | Each connection uses strict mode. |
| MariaDB counts only rows with a new value as changed. | The driver counts all selected rows, like the other systems. |
| MariaDB has no `RETURNING` in this builder. | `insert` returns the new number on every system. |

## Rules for the tables

- All names start with `depaper_`. On PostgreSQL and MariaDB the tables can be in the same database as the ones of the reference, see [takeover.md](takeover.md).
- A point in time is a `BIGINT` with microseconds since 1970 in UTC. The systems have different types and different precision for this, text in SQLite does not sort correctly when the fraction has a different length, and MariaDB needs extra tables for time zones. The server calculates the borders of a day or a year.
- A calendar date, such as the date of a document, is a `DATE`.
- A UUID is a `VARCHAR(36)`.
- Text compares by its exact characters. MariaDB tables have the collation `utf8mb4_nopad_bin`, so that `a`, `A`, `ä` and `a` with a space at the end are four names on every system. SQLite knows upper and lower case only for ASCII letters, so a search without regard to case needs a second column with the folded text, which the server writes.
- A name that is unique for each owner has a generated column `owner_key` with `COALESCE(owner_id, 0)`, and the unique index uses it. Without this column, two rows without an owner can have the same name. MariaDB 10.11 and 12.3 refuse `ON DELETE SET NULL` below a stored generated column, so the server removes the owner itself before it deletes a user.
- Large text, such as the content of a document, has its own table.
- Uniqueness is a rule of the database, never only a check in the program. A test inserts one name 20 times at the same moment on each system, and one insert wins.

## Measurement

Program: `crates/database/examples/measure.rs`. It creates 100,000 synthetic documents with 1,000 characters of text each, 50 users, 10 groups, 500 tags, 300,000 grants for groups and 100,000 field values, and it repeats each query 30 times.

Conditions: 2026-12-22, a Mac with ARM processor, each database in a container with one processor and 1 GB of memory, default settings of the images. The times are medians in milliseconds and include the transfer of the rows to the program. A Raspberry Pi is slower, and we have not measured one.

| Query | User | SQLite | PG 14 | PG 18 | MariaDB 10.11 | MariaDB 12.3 |
| --- | --- | --- | --- | --- | --- | --- |
| First page of all documents | superuser | < 0.1 | < 0.1 | < 0.1 | < 0.1 | < 0.1 |
| Count of all documents | superuser | 2.3 | 3.9 | 3.4 | 5.1 | 4.9 |
| IDs of all documents | superuser | 45.6 | 9.7 | 10.0 | 13.7 | 13.3 |
| First page of all documents | sees 10 | 49.4 | 16.5 | 17.0 | 52.5 | 48.6 |
| Count of all documents | sees 10 | 7.9 | 42.1 | 44.3 | 13.3 | 13.1 |
| First page of all documents | sees 60,054 | 0.1 | 12.8 | 10.8 | 7.3 | 7.4 |
| Count of all documents | sees 60,054 | 27.6 | 52.7 | 56.6 | 24.7 | 24.4 |
| IDs of all documents | sees 60,054 | 93.3 | 56.0 | 57.6 | 26.1 | 28.0 |
| Six filters, first page | sees 60,054 | 7.6 | 5.6 | 5.4 | 11.3 | 10.9 |
| Six filters, count | sees 60,054 | 7.5 | 5.7 | 5.5 | 12.0 | 10.9 |

The slowest single run of these rows took 192 ms, a count on PostgreSQL 14. Writing all rows took 2 to 5 seconds.

The permission rule exists in two forms. `EXISTS` asks for a grant of each document, and `IN` collects the granted documents first. The table shows `EXISTS`. `IN` is faster for most rows on SQLite and PostgreSQL, by up to ten times. On MariaDB 10.11 it is slower: the count for the user with 60,054 documents takes 143 instead of 25 ms, and the first page for the user with ten documents takes 199 instead of 53 ms. Depaper uses `EXISTS` everywhere: its slowest median is 93 ms, and there is one form to test.

This is the query for the first page with six filters and permissions, as the builder writes it. The line breaks are ours. For SQLite and PostgreSQL:

```sql
SELECT "id" FROM "model_documents"
WHERE "deleted_at" IS NULL
  AND ("model_documents"."owner_id" IS NULL
    OR "model_documents"."owner_id" = 2
    OR EXISTS(SELECT 1 FROM "model_document_user_grants"
              WHERE "document_id" = "model_documents"."id" AND "user_id" = 2)
    OR EXISTS(SELECT 1 FROM "model_document_group_grants"
              WHERE "document_id" = "model_documents"."id"
                AND "group_id" IN (SELECT "group_id" FROM "model_user_groups" WHERE "user_id" = 2)))
  AND ("model_documents"."id" IN (SELECT "document_id" FROM "model_document_tags" WHERE "tag_id" = 1)
    AND "model_documents"."id" NOT IN (SELECT "document_id" FROM "model_document_tags" WHERE "tag_id" = 2)
    AND "correspondent_id" IN (1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
    AND "created" >= '2008-09-27'
    AND LOWER("title") LIKE '%invoice%'
    AND "model_documents"."id" IN (SELECT "document_id" FROM "model_field_values"
                                   WHERE "field_id" = 1 AND "amount" > 100))
ORDER BY "created" DESC, "id" DESC LIMIT 25
```

For MariaDB:

```sql
SELECT `id` FROM `model_documents`
WHERE `deleted_at` IS NULL
  AND (`model_documents`.`owner_id` IS NULL
    OR `model_documents`.`owner_id` = 2
    OR EXISTS(SELECT 1 FROM `model_document_user_grants`
              WHERE `document_id` = `model_documents`.`id` AND `user_id` = 2)
    OR EXISTS(SELECT 1 FROM `model_document_group_grants`
              WHERE `document_id` = `model_documents`.`id`
                AND `group_id` IN (SELECT `group_id` FROM `model_user_groups` WHERE `user_id` = 2)))
  AND (`model_documents`.`id` IN (SELECT `document_id` FROM `model_document_tags` WHERE `tag_id` = 1)
    AND `model_documents`.`id` NOT IN (SELECT `document_id` FROM `model_document_tags` WHERE `tag_id` = 2)
    AND `correspondent_id` IN (1, 2, 3, 4, 5, 6, 7, 8, 9, 10)
    AND `created` >= '2008-09-27'
    AND LOWER(`title`) LIKE '%invoice%'
    AND `model_documents`.`id` IN (SELECT `document_id` FROM `model_field_values`
                                   WHERE `field_id` = 1 AND `amount` > 100))
ORDER BY `created` DESC, `id` DESC LIMIT 25
```

## Migrations with Ptah

Ptah is a program in Go. We checked each statement of this section with Ptah 0.44.0 and the servers named above.

**Source.** `crates/database/layout/schema.yaml` describes the wanted tables for all systems. It has overrides for one system where they are necessary.

**Writing.** `cargo xtask migration <name>` lets Ptah compare the schema file with the existing migrations and write a new migration for each system, with a step up and a step down. The author reads the SQL and can change it, for example to move data. The files are in `crates/database/layout/<system>/`, and a pull request shows them as normal SQL. `ptah.sum` protects them against later changes. [Database changes](../database-changes.md) has the steps.

**Tests.** CI applies the migrations on all systems and versions, and asks Ptah for differences from the schema file. It applies each MariaDB migration twice, kills Ptah in the middle of a migration on PostgreSQL and MariaDB, and starts four servers at the same time.

**Applying.** The migrations are inside the Depaper program. At the start, the server writes them to a temporary directory and runs `ptah migrations up`. Ptah is a file beside the server, with a fixed version. The server refuses another version, because the migrations were not tested with it. The address of the database goes to Ptah through an environment variable, so the password is not in the list of processes.

| Option for the start | Result | Reason |
| --- | --- | --- |
| The released `ptah` program beside the server | chosen | It is the program that Ptah's own tests cover. It has a versioned JSON answer, and a user can run `ptah migrations status` for help. |
| A small Go program that uses the Ptah library | rejected | It has 51 MB instead of 134 MB (15 instead of 44 MB compressed). But Depaper would need a Go build and its own error format, and the commands for repair would be missing. |
| Ptah as a separate container or a manual step | rejected | A user of the reference changes only the image name. |
| `ptah schema apply` without migration files | rejected | It removes tables that the schema file does not name. In a shared database those are the tables of the reference. |

**Cost.** Ptah adds 44 MB to the compressed image. In a container with one processor and 1 GB of memory, a start without a new migration takes 0.02 seconds and 87 MB. Ptah ends before the first worker starts.

**After a failure:**

| Case | PostgreSQL and SQLite | MariaDB |
| --- | --- | --- |
| A statement fails | The whole migration is undone. The server ends with the reason. The next start tries again. | The statements before it stay. The next start continues with the failed statement. |
| The process is killed | The whole migration is undone. The next start tries again. | Nobody knows whether the last statement took effect. Ptah reports `unknown` and stops. Depaper moves the mark back to the version before and applies the migration again from its start. |

The last case works because each MariaDB statement can run twice: `CREATE TABLE IF NOT EXISTS`, `ADD COLUMN IF NOT EXISTS` and so on. `cargo xtask migration` writes them in this form, and a test applies every migration twice. A migration that moves data must follow the same rule.

A migration of MariaDB is therefore not "completely or not at all" in the database. For the user it is: the server accepts requests only after the last statement.

**Two containers at the same time.** Ptah has a lock on PostgreSQL and MariaDB. On SQLite the second run ends with `database is locked`, and so does a second connection while the first one creates the file. Depaper therefore has its own lock for the whole preparation: an advisory lock on PostgreSQL, `GET_LOCK` on MariaDB and a locked file beside the SQLite database. The second server waits, finds a finished schema and starts.

**An older program on a newer database** is refused, and nothing changes. Going back to an older version needs a backup. The server never runs the steps down, because they delete data.

**Limits that we found in Ptah 0.44.0:**

- It cannot use a client certificate for MariaDB, which is a setting of the reference (`ssl.cert`, `ssl.key`). This concerns #22.
- A comparison ignores a type that the YAML file sets for one system, and proposes the same change again. `cargo xtask migration` and the tests for SQLite and MariaDB compare with rendered SQL, which is correct.
- On PostgreSQL 14 it cannot compare foreign keys that come from an SQL file, and calls them undecided. The test uses the YAML file there.
- `sqlite://` with an encoded question mark opens another file without an error. Depaper uses the form `sqlite:file:`, which is correct.
- A migration cannot say that its statements may run twice. With such a mark, Ptah could continue on MariaDB by itself.

## What this makes harder

- Each change of the tables has three SQL files, and tests need three systems. Developers run the servers with `dev/compose.yaml`.
- Functions that only one system has, such as the search functions of PostgreSQL, are not available to common queries.
- SQLite needs a local disk. Its write-ahead log does not work on network file systems.

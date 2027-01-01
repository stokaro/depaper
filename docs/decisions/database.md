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

The layer has five operations, `fetch_all`, `fetch_optional`, `fetch_one`, `execute` and `insert`, and one condition for sets of IDs, `id_in_set`. It removes the differences that we found between the systems:

| Difference | Rule in the layer |
| --- | --- |
| SQLite has one writer. A transaction that reads first and writes later fails when another one was faster. | Each transaction takes the write lock at its start and waits up to 30 seconds, or as long as `timeout` in `PAPERLESS_DB_OPTIONS` says. |
| MariaDB uses REPEATABLE READ by default, and simultaneous changes of one row fail or read old values. | Each connection uses READ COMMITTED, like PostgreSQL. |
| MariaDB 12.3 refuses to change a row that another transaction changed since the statement began (error 1020). Other systems take the new row. | The error counts as a conflict, and the change runs again. |
| PostgreSQL compiles queries that it expects to be slow (JIT). For the counts and rights in our lists, this took up to ten times as long as the query. | Each connection turns it off. |
| MariaDB can cut values that are too long. | Each connection uses strict mode. |
| MariaDB counts only rows with a new value as changed. | The driver counts all selected rows, like the other systems. |
| MariaDB has no `RETURNING` in this builder. | `insert` returns the new number on every system, and an error when a conflict rule skipped the row. It is not for `ON CONFLICT DO UPDATE`. That statement needs `execute`, and a second statement reads the row. |
| A statement can bind 32,766 values on SQLite and 65,535 on the servers. | `id_in_set` binds a set of IDs as one JSON text. On MariaDB the set is a derived table with `DISTINCT`, because version 10.11 otherwise reads the text again for each row that `UPDATE` or `DELETE` looks at. |
| Each system sorts text in its own order, and knows other capital letters. | Lists sort by a column with the ending `_sort`, and filters use one with the ending `_fold`, see the rules below. |

## Connections to a server

Four users open connections: the pool, the lock for the preparation, the reader of old tables, and Ptah. All of them follow the same settings, and none may end with less protection than the settings demand. `sqlx` encrypts with `rustls` and the certificate authorities of the operating system. The alternative `native-tls` needs OpenSSL on Linux.

| Setting | Pool, lock and reader | Ptah |
| --- | --- | --- |
| PostgreSQL `prefer` | encrypted when the server can | the same |
| PostgreSQL `require` | encrypted, the server is not checked | the same |
| PostgreSQL `verify-ca` | authority checked, those of the operating system count too | authority checked |
| PostgreSQL `verify-full` | authority and host name checked | the same |
| PostgreSQL client certificate | yes | yes |
| MariaDB `PREFERRED`, `REQUIRED` | as with PostgreSQL | the same, with `ssl-mode=REQUIRED`, or `tls=false` if the first connection found no encryption |
| MariaDB `VERIFY_CA` | authority checked, those of the operating system count too | authority checked, with `ssl-ca` and `ssl-mode=VERIFY_CA` |
| MariaDB `VERIFY_IDENTITY` | authority and host name checked | the same, with `ssl-ca` |
| MariaDB client certificate | yes | yes |

`crates/database/tests/encryption.rs` tries each row with real servers, and with servers that only pretend to have no encryption. These rules follow:

- **A certificate authority or a client certificate raises the mode.** With PostgreSQL's own library, `prefer` and an authority give a connection that can end without encryption. Depaper treats an authority as `verify-ca` and a client certificate as `require`.
- **`verify-ca` and `VERIFY_CA` give a warning.** `sqlx` always adds the authorities of the operating system to the one in the settings. Without a check of the host name, the holder of any public certificate could pretend to be the server. `verify-full` and `VERIFY_IDENTITY` do not have this problem.
- **`prefer` goes on without encryption, with a warning, when the handshake fails.** `rustls` refuses certificates of X.509 version 1 and protocols before TLS 1.2, which old set-ups with their own certificates still have. Programs with OpenSSL accept such a certificate when they do not check the server. Without this rule, an installation with a server like that would not start with its unchanged settings. A connection that ends without an answer is no such sign, because a restart of the server looks the same. Depaper tries it a second time first.

The pool has at most ten connections by default. A connection that the server closed is found by a short question before its next use, and replaced.

`connect_timeout` limits each attempt of the first connections, and of Ptah with PostgreSQL. A request waits at least ten seconds for a connection of the pool, also with a smaller value, because the time includes the wait for other requests. With MariaDB, Ptah applies the value only to the network connection and gives up after ten seconds in any case.

## Rules for the tables

- All names start with `depaper_`. On PostgreSQL and MariaDB the tables can be in the same database as the ones of the reference, see [takeover.md](takeover.md).
- A point in time is a `BIGINT` with microseconds since 1970 in UTC. The systems have different types and different precision for this, text in SQLite does not sort correctly when the fraction has a different length, and MariaDB needs extra tables for time zones. The server calculates the borders of a day or a year.
- A filter for a part of a point in time without the year, such as `added__month=2` or `added__day=15`, has no single border. The server reads the oldest and the newest value, calculates one range for each matching month or day between them in its time zone, and joins the ranges with `OR`. For ten years these are 10 ranges for a month and 120 for a day.
- A calendar date, such as the date of a document, is a `DATE`. It has no time zone, so a filter for its month or day uses the function of the system, `EXTRACT` or `strftime`.
- A UUID is a `VARCHAR(36)`.
- Text compares by its exact characters. MariaDB tables have the collation `utf8mb4_nopad_bin`, so that `a`, `A`, `ä` and `a` with a space at the end are four names on every system.
- A text that a filter searches without regard to case has a second column with the ending `_fold`, for example `name_fold`. SQLite knows upper and lower case only for ASCII letters, and PostgreSQL depends on the settings of the database, so the server writes this column. The function `folded` of `depaper-database` makes the value, and the text of the user goes through the same function: every character becomes lowercase by the rules of Unicode without regard to the language or the place in the word, and the result has the composed form NFC. Accents and `ß` stay. The result can be three times as long as the text, so the column is that much longer.
- A name or title that sorts a list has another column with the ending `_sort`, for example `name_sort`. The function `sort_key` makes it from the folded text: without accents, not longer than 255 characters. The column has the collation `C` on PostgreSQL, so all systems compare it character by character, and a list sorts by this column and then by the ID. #37 asks for the order by name without regard to case, and #33 sorts documents by title and by the names of other objects. Without this column, the names a, A, a b, ab, b, B, é, f, _x have this order on PostgreSQL, and the order A, B, _x, a, a b, ab, b, f, é on SQLite and MariaDB. A test compares the order on all systems.
- A condition with a list of IDs uses `id_in_set` when a client or the data decides how long the list is. A page can have 100,000 IDs (#25), and the result of a search is combined with all filters (#49). Tests read with 100,000 IDs, and change and delete 10,000 of 20,000 rows within a time limit, on all systems.
- A name that is unique for each owner has a generated column `owner_key` with `COALESCE(owner_id, 0)`, and the unique index uses it. Without this column, two rows without an owner can have the same name. MariaDB 10.11 and 12.3 refuse `ON DELETE SET NULL` below a stored generated column, so the server checks that a user has no objects before it deletes the user.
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

The program also asks for the documents of a set with 100,000 IDs. We measured this later and under other conditions: the program ran on another computer than the servers, and other work ran at the same time. The median for the first page was 26 ms on SQLite, 101 to 141 ms on PostgreSQL and 88 to 90 ms on MariaDB.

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

**Tests.** CI applies the migrations on all systems and versions, and asks Ptah for differences from the schema file. It applies each MariaDB migration twice to tables with rows and compares the content, kills Ptah in the middle of a migration on PostgreSQL and MariaDB, and starts four servers at the same time.

**Applying.** The migrations are inside the Depaper program. At the start, the server writes them to a temporary directory and runs `ptah migrations up`. Ptah is a file beside the server, with a fixed version. The server refuses another version, because the migrations were not tested with it. The address of the database goes to Ptah through an environment variable, so the password is not in the list of processes.

Ptah refuses statements that delete data, such as `DROP COLUMN`, `DROP TABLE` and on PostgreSQL also `DROP NOT NULL`, until a person confirms them. At the start of a server nobody can do that, so Depaper always confirms (`--allow-destructive`). The review of the pull request is the place where a person decides about such a statement.

| Option for the start | Result | Reason |
| --- | --- | --- |
| The `ptah` program beside the server | chosen | It is the program that Ptah's own tests cover. It has a versioned JSON answer, and a user can run `ptah migrations status` for help. |
| A small Go program that uses the Ptah library | rejected | It has 51 MB instead of 134 MB (15 instead of 44 MB compressed). But Depaper would need a Go build and its own error format, and the commands for repair would be missing. |
| Ptah as a separate container or a manual step | rejected | A user of the reference changes only the image name. |
| `ptah schema apply` without migration files | rejected | It removes tables that the schema file does not name. In a shared database those are the tables of the reference. |

**Which revision.** Usually this is a release. Since 2027-01-01 it is a commit of Ptah's main branch, because no release can show a client certificate to MariaDB or check only the certificate authority there ([#229](https://github.com/stokaro/depaper/issues/229)). `tools/install-ptah.sh` builds it with Go. The version names the commit, and Go compares the checksums of all modules with a public database. This is for the time until the next release of Ptah.

**Cost.** Ptah adds 44 MB to the compressed image. In a container with one processor and 1 GB of memory, a start without a new migration takes 0.02 seconds and 87 MB. Ptah ends before the first worker starts.

**After a failure:**

| Case | PostgreSQL and SQLite | MariaDB |
| --- | --- | --- |
| A statement fails | The whole migration is undone. The server ends with the reason. The next start tries again. | The statements before it stay. The server ends with the reason. After a failed change of data, the next start continues with the failed statement. After a failed change of the schema, Ptah reports `unknown`, and the migration starts again as in the next row. |
| The process is killed | The whole migration is undone. The next start tries again. | Nobody knows whether the last statement took effect. Ptah reports `unknown` and stops. Depaper moves the mark back to the version before and applies the migration again from its start. |

The last case works because each MariaDB statement can run twice: `CREATE TABLE IF NOT EXISTS`, `ADD COLUMN IF NOT EXISTS` and so on. `cargo xtask migration` writes them in this form. A migration that moves data needs more: the whole migration must give the same result when it starts again from its first statement. The test finds a violation in both cases.

A migration of MariaDB is therefore not "completely or not at all" in the database. For the user it is: the server accepts requests only after the last statement.

**Two containers at the same time.** Ptah has a lock on PostgreSQL and MariaDB. On SQLite the second run ends with `database is locked`, and so does a second connection while the first one creates the file. Depaper therefore has its own lock for the whole preparation: an advisory lock on PostgreSQL, `GET_LOCK` on MariaDB and a locked file beside the SQLite database. The second server waits, finds a finished schema and starts.

The lock on a server belongs to a connection that has nothing to do during the migrations. A server can end such connections, with `idle_session_timeout` on PostgreSQL and `wait_timeout` on MariaDB. Depaper switches the first limit off and sets the second one to a year for this connection. The connection can still break, so `SetupLock::check` asks whether the lock is still there. The preparation calls it before its last step, and the takeover calls it more often, see [takeover.md](takeover.md).

**An older program on a newer database** is refused, and nothing changes. Going back to an older version needs a backup. The server never runs the steps down, because they delete data.

**Limits that we found in Ptah 0.44.0:**

- A comparison ignores a type or a collation that the YAML file sets for one system, and proposes the same change again. `cargo xtask migration` and the tests for SQLite and MariaDB compare with rendered SQL, which is correct.
- On PostgreSQL 14 it cannot compare foreign keys that come from an SQL file, and calls them undecided. The test uses the YAML file there.
- `sqlite://` with an encoded question mark opens another file without an error. Depaper uses the form `sqlite:file:`, which is correct.
- On MariaDB it reports `unknown` for a change of the schema that the server refused with an error, as if the program had been killed.
- It does not write a migration that removes a `NOT NULL` column without a default on SQLite, because it cannot write the step down. [Database changes](../database-changes.md) has the way around it.
- A migration cannot say that its statements may run twice. With such a mark, Ptah could continue on MariaDB by itself.

## What this makes harder

- Each change of the tables has three SQL files, and tests need three systems. Developers run the servers with `dev/compose.yaml`.
- Functions that only one system has, such as the search functions of PostgreSQL, are not available to common queries.
- SQLite needs a local disk. Its write-ahead log does not work on network file systems.

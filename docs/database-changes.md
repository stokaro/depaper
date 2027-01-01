# Database changes

This page explains how the tables of Depaper change. The reasons are in [the decision about the database](decisions/database.md).

## Write a migration

1. Start the database servers. Their data is in memory, and they listen only on this machine.

   ```sh
   docker compose -f dev/compose.yaml up --wait
   ```

2. Change `crates/database/layout/schema.yaml`. Follow the [rules for the tables](decisions/database.md#rules-for-the-tables).

3. Let Ptah write the migration for each system. The name says what changes.

   ```sh
   cargo xtask migration add_documents
   ```

   This command installs the pinned version of Ptah in `target/ptah`.

4. Read every new file in `crates/database/layout/sqlite`, `postgres` and `mariadb`. If data has to move, add the statements. The rules for this are below. After a change by hand, update the checksums:

   ```sh
   target/ptah/ptah migrations hash --migrations-dir crates/database/layout/mariadb
   ```

5. Run the tests on all systems.

   ```sh
   cargo xtask check --databases
   ```

A migration that is in a release never changes again. Write a new one instead. The only exception is [below](#correct-a-migration-that-fails).

## Remove columns and tables

Depaper applies statements that delete data, such as `DROP COLUMN` and `DROP TABLE`, without a question. The review of the pull request decides about them, so say in its description what is lost.

Ptah writes a step down for each migration, and on SQLite it cannot do that for a removed column that is `NOT NULL` and has no default. Remove such a column in two migrations: the first one makes it nullable, the second one removes it.

## Move data

On MariaDB, a migration that was interrupted starts again from its first statement, also when some of its statements took effect. So the whole migration must give the same result when it runs a second time.

- `UPDATE depaper_tags SET name = CONCAT(name, 'x')` is wrong, because the second run adds another `x`. Compute the new value from data that the migration does not change.
- A migration that copies a column and then removes it is wrong, because the second run does not find the column. Copy in one migration, and remove in the next one.

The test `every_mariadb_migration_can_run_twice` writes rows into all tables, applies each migration two times and compares the content.

## Read before the migrations

A start looks at its own tables before it applies the migrations, for example to see whether a takeover has ended. The tables can be those of an older version. On MariaDB, they can also be in the middle of a migration, because the server keeps each statement alone and somebody can interrupt a start after every one of them. So code that runs there asks first whether all columns that it reads are there, and it never relies on their order. `State` in `crates/takeover/src/lib.rs` is the only such code. The tests in `crates/takeover/tests/migrations.rs` stop after each statement of all migrations, also of new ones.

## Correct a migration that fails

A migration that is in a release never changes, with one exception: it fails for some users, and the next release has to correct it. On PostgreSQL and SQLite nothing of a failed migration remains, so every statement can change.

On MariaDB, the statements before the failed one took effect. Change only the failed statement and the ones after it. A change of an earlier statement has one of two results:

- If the failed statement changes data, Ptah refuses the migration with "committed statement prefix changed".
- If the failed statement changes the schema, the migration starts again from its first statement and reports no error. But a form such as `CREATE TABLE IF NOT EXISTS` finds the table of the first attempt and changes nothing, so the schema is wrong.

## Conflicts between branches

If two branches add a migration with the same number, the file `ptah.sum` has a conflict in Git. Remove the files of your migration, take the state of `main`, and run step 3 again.

## Types

Write the type for PostgreSQL in the schema file. Set another type for one system only where the systems differ:

```yaml
content: { type: TEXT, not_null: true, platform: { mariadb: { type: LONGTEXT } } }
```

`TEXT` has only 64 KB on MariaDB.

The collation follows the same rule. A [column for the order of a list](decisions/database.md#rules-for-the-tables) looks like this:

```yaml
name_sort:
  type: VARCHAR(255)
  not_null: true
  collate: C
  platform: { sqlite: { collate: BINARY }, mariadb: { collate: utf8mb4_nopad_bin } }
```

Each table needs the character set and the collation for MariaDB, as in the existing tables.

## Test with other versions or another machine

`POSTGRES_VERSION` and `MARIADB_VERSION` select the images. The tests and `cargo xtask migration` look for the servers at the addresses in `DEPAPER_TEST_POSTGRES` and `DEPAPER_TEST_MARIADB`, for example `127.0.0.1:55432`. They sign in as administrator with the password from `dev/compose.yaml`, so use servers that contain nothing else.

## Change the version of Ptah

Depaper uses a revision of Ptah that is not released yet, because no release can use a [client certificate for MariaDB](decisions/database.md#connections-to-a-server). To take another revision, run `go list -m ptah.run@<commit>`. It prints the version for `crates/database/src/ptah.rs` and `tools/install-ptah.sh`. Then run the tests on all systems.

When a release has what Depaper needs, let the script download the archive of the release again, with the checksums from its `checksums.txt`.

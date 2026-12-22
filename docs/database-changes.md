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

4. Read every new file in `crates/database/layout/sqlite`, `postgres` and `mariadb`. If data has to move, add the statements. Each statement for MariaDB must also work when it runs a second time. After a change by hand, update the checksums:

   ```sh
   target/ptah/ptah migrations hash --dir crates/database/layout/mariadb
   ```

5. Run the tests on all systems.

   ```sh
   cargo xtask check --databases
   ```

A migration that is in a release never changes again. Write a new one instead.

If two branches add a migration with the same number, the file `ptah.sum` has a conflict in Git. Remove the files of your migration, take the state of `main`, and run step 3 again.

## Types

Write the type for PostgreSQL in the schema file. Set another type for one system only where the systems differ:

```yaml
content: { type: TEXT, not_null: true, platform: { mariadb: { type: LONGTEXT } } }
```

`TEXT` has only 64 KB on MariaDB. Each table needs the character set and the collation for MariaDB, as in the existing tables.

## Test with other versions or another machine

`POSTGRES_VERSION` and `MARIADB_VERSION` select the images. The tests and `cargo xtask migration` look for the servers at the addresses in `DEPAPER_TEST_POSTGRES` and `DEPAPER_TEST_MARIADB`, for example `127.0.0.1:55432`. They sign in as administrator with the password from `dev/compose.yaml`, so use servers that contain nothing else.

## Change the version of Ptah

Change the version in `crates/database/src/ptah.rs` and `tools/install-ptah.sh`, and take the checksums from `checksums.txt` of the release. Then run the tests on all systems.

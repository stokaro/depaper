# The versions of paperless-ngx that Depaper takes over

Issue: [#73](https://github.com/stokaro/depaper/issues/73). Date: 2026-12-24.

Approval: the owner asked on 2026-12-24 to work through the backlog, the record follows the recommendation of the issue, and the owner gives feedback after a test of the whole result.

## Decision

Depaper takes over databases whose tables are those of paperless-ngx v3.6.3, and no others. These are options A and D of the issue.

| | Version |
| --- | --- |
| Oldest accepted version | v3.6.0 |
| Newest accepted version | v3.6.3, which is also the newest release on the day of this record |

With every other database, Depaper stops before its first change. The message names the version that it recognizes, the last change in the database, and the next step. [The migration guide](../migration.md#versions) has all steps.

| Database | What the user does |
| --- | --- |
| version 2 before v2.20.15 | starts v2.20.15 once, then v3.6.3 once, then Depaper |
| v2.20.15, and v3.0 to v3.5 | starts v3.6.3 once, then Depaper |
| v3.6.0 to v3.6.3 | starts Depaper |
| newer, with other tables | continues with paperless-ngx until a release of Depaper knows the version |

## What a database says about its version

A database does not contain the version that wrote it. It has the table `django_migrations` with the names of the changes that built its tables. So Depaper compares this list with the one of v3.6.3, for paperless-ngx and for its libraries. The takeover then also looks for each column that it reads.

Two versions with the same list look the same. This has three effects:

- v3.6.0 to v3.6.3 have the same 251 changes and the same tables. They are one case for Depaper, so the oldest accepted version is v3.6.0 without any work.
- A version after v3.6.3 that changes no table is accepted, also if its number begins with v3.7. Depaper cannot notice it. Option D wanted to accept only versions of the same minor series, and this is not possible. The risk is small: the data has the form that Depaper knows, but a new version can give an old column a new meaning.
- Depaper cannot tell v2.20.15 from v2.20.13. Its message says so, and the first step for a user who is not sure is v2.20.15.

Depaper also stops at a part that it does not know, wherever the part is in the list. An update adds a new part at the end, but a new installation has its parts in another order, so the place says nothing.

Two lists in `crates/takeover/src/versions.rs` have the exceptions, with full names. The first one has the parts of earlier versions, whose names stay in the table when an update removes the part. The second one has the short forms of old changes, which an update from version 2 adds at the end. A name that only looks like one of these is unknown, and the message says it.

## Measurement

We started the releases with a new SQLite database on 2026-12-24, waited until the container was healthy, stopped it and read the database file with ordinary tools.

| Versions | Changes | Last change of the part `documents` |
| --- | --- | --- |
| v2.20.0 | 215 | `1074_workflowrun_deleted_at_workflowrun_restored_at_and_more` |
| v2.20.13, v2.20.14, v2.20.15 | 216 | `1075_workflowaction_order` |
| v3.0.0, v3.0.5 | 237 | `0022_add_perf_indexes` |
| v3.1.0, v3.1.3 | 242 | `0025_workflowaction_apply_ai_suggestions` |
| v3.2.0, v3.2.1 | 244 | `0026_alter_document_archive_checksum_and_more` |
| v3.3.0, v3.3.4, v3.4.0, v3.4.2 | 247 | `0027_documentbarcode` |
| v3.5.0, v3.5.1 | 250 | `0030_note_format` |
| v3.6.0, v3.6.1, v3.6.2, v3.6.3 | 251 | `0031_ocrtemplate_ocrtemplatezone` |

The versions of one row have the same list and the same tables.

## Reasons

- **No own conversion of older databases (option B).** The step from version 2 to version 3 changes data: it reads every file for new checksums, and rewrites saved views. paperless-ngx does this itself, and a second implementation could only be wrong in other cases. The price is one more start of paperless-ngx for people who stayed on version 2.
- **A list and not a promise for newer versions.** A database with an unknown change can have data that Depaper would lose without a word.
- **paperless-ngx publishes often.** Five of the six minor versions after v3.0 changed the tables. So users will arrive with a newer database, and the list has to grow with each release of Depaper.

## How the list grows

A pull request that moves Depaper to a newer version does these steps:

1. Start the new version with an empty data folder, and with the test installation of [`crates/takeover/tests/reference`](../../crates/takeover/tests/reference/README.md), which takes the version from `REFERENCE_VERSION`. Compare `django_migrations` and the tables with those of the version before.
2. If they are the same, only the name of the newest accepted version changes, in `ACCEPTED` in [`versions.rs`](../../crates/takeover/src/versions.rs), here and in the guide.
3. If they differ, the takeover learns the new tables first. Then the last changes in `versions.rs` move on, the old ones become a row in the list of earlier versions, and the test data is recorded again. The oldest accepted version becomes the first one with the new tables.

Depaper takes over only one form of the tables at a time. An older database needs one start of the newest accepted version, as today.

The [reported version](reported-version.md) is another decision. It says which contract the API follows.

## What would change this decision

- Many users with version 2 who cannot start version 3, for example because their documents are too large for the new checksums. Then option B becomes worth its cost.
- A version of paperless-ngx that writes its number into the database. Then Depaper can also check versions that change no table.

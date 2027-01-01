# Commands

The program `depaper` has the maintenance commands of paperless-ngx v3.6.3 under their known names, so that scripts and cron jobs keep working. `depaper --help` lists the commands, and `depaper <command> --help` shows the options.

## How to call them

In the [container](image.md):

```sh
docker compose exec webserver document_index reindex
docker compose exec webserver python3 manage.py document_index reindex
docker compose run --rm webserver manage_superuser
```

Both forms do the same. `changepassword`, `check`, `invalidate_cachalot` and `migrate` have only the second one there, and `depaper <command>` works for all. The image has no Python: the name `python3` only passes the command after `manage.py` on to Depaper, and refuses everything else.

Without a container:

```sh
depaper document_index reindex
```

A command reads the same settings as the server, checks the installation first, and can run while the server runs. In the container it gives up root before it reads or writes files.

| Exit code | Meaning |
| --- | --- |
| 0 | The work is done. |
| 1 | The command failed. The last line says why. |
| 2 | The name of the command or an option is unknown, or a value has the wrong form, for example a word in place of a number. |

Messages go to the standard error output, line by line and without control characters, so they are readable in the log of a cron job. All commands except `check` and `old-database` also write to the [log files](logs.md).

## Commands that work

| Command | What it does |
| --- | --- |
| `check` | Looks for mistakes in the installation and changes nothing, see [checks at the start](settings.md#checks-at-the-start). With `--ai`, also [preview model services and document counts](settings.md#ai) in an existing Depaper database. |
| `migrate` | Prepares the database, and takes over the data of paperless-ngx if there is any. The server does this at each start too. |
| `createsuperuser` | Creates a superuser. It asks for the name, the mail address and the password. |
| `changepassword <user>` | Sets a new password for a user. |
| `invalidate_cachalot` | Prints that there is nothing to clear and ends with 0. Depaper has no database read cache. The command leaves the database and search index alone. |
| `manage_superuser` | Creates the first administrator from the [settings](settings.md#first-administrator). |
| `convert_mariadb_uuid` | Does nothing and ends with 0. Depaper reads both forms of a UUID in an [old database](decisions/takeover.md#mariadb), and its own tables have no column of this type. |
| `document_fuzzy_match` | [Compare document texts](#find-nearly-identical-documents) and optionally move matches to the trash. |
| `document_archiver` | Reads the documents that have no archive file, or a lost one, [again](documents.md#reading-a-document-again): the text, the archive file and the thumbnail. `--overwrite` reads all documents, and `--document 15` only this one. |
| `document_thumbnails` | Draws the thumbnails of all documents again, or of one with `--document 15`. The texts and the archive files stay. |
| `document_consumer` | Gives the files of the [consumption folder](imports.md#the-consumption-folder) to the server, and goes on with new ones until you stop it. The server does this itself, unless `PAPERLESS_CONSUMER_DISABLE` is on. `document_consumer <folder>` does it with another folder. With `--oneshot`, it ends when the files that are there now are given to the server. A running server does the imports. |
| `document_create_classifier` | Learns which labels new documents need, see [automatic-matching.md](automatic-matching.md). The server does this by itself. The command prints what is left and how long it took. It ends with 0 if there was nothing to learn, and with 1 if no document is without an inbox tag. It needs the `PAPERLESS_SECRET_KEY` of the server. |
| `document_exporter <folder>` | Writes a [backup](export.md) of documents and records. Check [what the export leaves out](export.md#what-is-not-in-it) before you choose a backup method. |
| `document_importer <source>` | Restores an [export](export.md#import-an-export) of Depaper or paperless-ngx v3.6.3 from a directory or ZIP file into an empty archive. |
| `document_index reindex` | Builds the [search index](search.md) again. |
| `document_renamer` | Gives the files of all documents the names that they should have, see [file-names.md](file-names.md#all-documents-at-once). |
| `document_retagger` | [Apply matching rules again](#apply-matching-rules-again) to documents already in the archive. |
| `document_sanity_checker` | Compares the files of all documents with the database, and prints a table with what is missing, damaged or belongs to nothing, see [the check of the files](file-check.md). It changes nothing. The exit code is 0 also if there are problems. With `--fail-on-errors`, it is 1 if a document has an error. |
| `document_index optimize` | Does nothing and ends with 0, because the index needs no such care. It exists for old cron jobs. |
| `document_llmindex` | [Maintains the passage index](#maintain-the-passage-index) for model requests. |
| `mail_fetcher` | [Fetches the mails](mail.md#when-the-mails-come) of all accounts, and ends when their files wait for the import. With `PAPERLESS_EMAIL_TASK_CRON=disable`, it first does the [actions](mail.md#what-happens-to-the-mail) that are still open from earlier. A running server does the imports, and the actions for the new mails. If another fetch is running, it does nothing. The exit code is 0 also when an account has a problem, as in v3.6.3. The last line names these accounts. |
| `prune_audit_logs` | Deletes the entries of the [history](documents.md#history) whose object does not exist anymore, all or none of them, and prints the kind and the number of each object. The entries of documents in the trash stay. The server can run meanwhile. With SQLite, other changes wait until the deletion ends, about a second for a million entries. |

`document_archiver` and `document_thumbnails` can run beside the server. With `--processes 4`, they read four documents at the same time and use up to four processors. Without the option, they use a quarter of the processors, and at least one. A document that nobody can read stays as it is: the log has its number and the reason, and the command goes on and ends with 0, as in v3.6.3. After Ctrl+C or a signal, the documents in work stay as they were, and the exit code is 1. The next run begins with the first document again.

`depaper serve` starts the server. `depaper old-database` is about the old data of a [takeover](decisions/takeover.md). Its three commands work without the checks of the installation, because they are a way out when something is wrong:

- `report` prints the files that the last start did not find, the documents that only the old database has, the files of [removed documents](trash.md#beside-an-old-installation) that wait for the end of the old data, and the [old names](migration.md#new-names-for-files) of files that Depaper has renamed. It also says how many passwords of mail accounts the old data has in clear text. It writes to the standard output and changes nothing.
- `ignore` ends the messages of the start about them.
- `take-over` removes the data of Depaper and takes the old data over at the next start. It asks for a confirmation of each loss with an option.

`migrate` and `createsuperuser` accept `--noinput` and `--no-input`.

### Find nearly identical documents

Run `depaper document_fuzzy_match --ratio 85` to list pairs, closest first. The default is 85 percent. Use 100 for equal text. The command compares current versions outside the trash, skips empty text and ignores case. Punctuation becomes spaces. The score is twice the length of the longest common subsequence divided by the combined length. The command holds normalized texts and matching pairs in memory. Doubling the number of documents roughly quadruples the number of comparisons.

`--processes 2` compares with two threads. Without this option there is one thread for every four processors, and a single one on a smaller computer. Use `--url https://dms.example.test` for full links and `--no-progress-bar` for quiet progress.

Review the table before using `--delete`. Answer `yes` or `y` to move each higher ID in column B to the trash once. In pairs A–B and B–C, both B and C go, even when A and C differ. Restore mistakes before the trash is emptied. Without a terminal, deletion requires `--yes`, which skips the question.

## Apply matching rules again

After you change a [matching rule](matching.md), try it on a few existing documents. This example previews the inbox documents with IDs from 12 to 30, including both ends. The links use the address you supply.

```sh
depaper document_retagger -c -T -t -s --inbox-only --id-range 12 30 --suggest --base-url https://dms.example.test
```

Choose at least one field. With none, the command explains the choices and exits successfully.

| Option | Field |
| --- | --- |
| `-c`, `--correspondent` | Correspondent |
| `-T`, `--tags` | Tags and their parents |
| `-t`, `--document_type` | Document type |
| `-s`, `--storage_path` | Storage path |

Without `-i` (`--inbox-only`) or `--id-range`, the command checks all documents outside the trash. It uses the newest text and the labels the owner can see. By default it adds tags and fills empty fields. If several choices fit a single field, it leaves the field alone. Add `--use-first` to take the first by name.

**Preview with `--suggest` before using `-f` (`--overwrite`).** Overwrite can replace a value or clear it if nothing matches. It removes tags whose rules no longer match, but keeps inbox tags, tags without an active rule and parents of tags that stay. A rule that cannot run does not justify removing its tag. If the classifier is unavailable, existing automatic assignments stay.

Review the additions and removals, then repeat the command without `--suggest` to save them. The command checks the documents again. Each document is saved separately, so earlier changes remain if you stop it. A change updates search and can [move the files](file-names.md). Use `--no-progress-bar` to silence progress messages. The totals count actual differences. Up to 100 matching messages follow the totals.

## Maintain the passage index

Review the [service and document count](settings.md#index-document-passages)
before enabling this index. Run `depaper document_llmindex` with one action.
The commands accept `--no-progress-bar`. With indexing off they report
that fact and exit successfully without sending data.

| Action | Effect |
| --- | --- |
| `update` | Add missing documents and refresh changed ones. Remove passages for documents that no longer exist. The first run builds the index. |
| `rebuild` | Send all active documents to the approved embedding service again. |
| `compact` | Reclaim unused space locally. Skip the operation if another writer is busy. |
| `migrate` | Check the local index format without contacting a model. This is the first Depaper format. A current or absent index needs no conversion. |

Readers can use the previous committed index during an update. A failed
run leaves the originals untouched. Fix the problem and run `update` again.

## Other commands

Commands that belong to the framework of paperless-ngx, such as `shell` or `dbshell`, do not exist in Depaper. They end with the exit code 2.

## Add a command

The description at the top of [`apps/depaper/src/commands.rs`](../apps/depaper/src/commands.rs) has the rules. Write a type with the trait `Maintenance`, and add `here::<YourType>()` to `COMMANDS`. Add the command to the table above.

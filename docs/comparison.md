# Comparison with paperless-ngx

To compare response times and verify which documents each account sees, [time the first page of documents](list-speed.md).

The suite in `comparison/` sends the same requests to paperless-ngx v3.6.3 (the reference) and to Depaper, then reports the differences ([#17](https://github.com/stokaro/depaper/issues/17)). It uses HTTP, WebSocket, documented commands and files in the media and export folders. Implementers can [add cases](#add-a-case) and run them without opening the [source of the reference](#no-source-of-the-reference).

```sh
cargo xtask compare                       # Depaper against the recorded answers, without Docker
cargo xtask compare check tags/           # only the cases whose names begin like this
cargo xtask compare check --accept        # add the cases that pass now to comparison/passing.txt
cargo xtask compare record --changed      # ask the reference for the answers that are missing
cargo xtask compare check-reference       # compare a new reference with the stored answers
cargo xtask compare check-takeover        # Depaper on what a filled reference leaves
cargo xtask compare check-takeover --from-export  # restore only the exported files
cargo xtask compare check-update --from <folder>  # this Depaper on what an earlier one leaves
cargo xtask compare stop                  # remove a reference that --keep left
```

A pull request runs only the first command, because it needs no reference. CI splits it into two jobs, `check --skip-corpus` and `check corpus/`, because the [search part](#search) has to import many documents. The workflow `comparison.yml` runs `check-reference`, the first command, `check-takeover` and `check-update` every week, in jobs of their own. Start it by hand before a release.

The reference needs much more time than Depaper. So the workflow divides its cases over three jobs with `check-reference --skip-corpus --part 1/3` and so on. Each run names the files whose cases took ten seconds or more. If a job comes near its limit, look there first, and then add a part.

The report is in `target/comparison/report.md` and in the summary of the CI run. It counts all operations of the API description, also those without a case. `target/comparison/failures.txt` names each difference with the case, the request and the field.

The suite prints the name of each case when it begins. The run ends if a case or a start of Depaper takes more than five minutes, or if three requests in a row get no answer in a minute. It names the last step then, and shows the end of the server's log. So the last lines of a job always say where it hung.

The task cancellation and asynchronous trash restore paths are Depaper additions. The comparison cases for the legacy restore keep using `POST /api/trash/`. The document list also fills `duplicate_documents` when the request explicitly asks for it.

## What makes a run fail

`comparison/passing.txt` lists the cases that Depaper passes. A run fails when

- a case in this list has a difference or does not exist anymore, or
- a case passes and is not in the list. Nobody would notice when it breaks later. Run `check --accept` and commit the list. On `main` this is only a message, because two pull requests can each be right and make one more case pass together.

`--accept` only adds cases. If a case must leave the list, name it with `check --remove "tags/list"`, or only one line of it with `check --remove "tags/list (viewer, v9)"`, and say in the pull request why Depaper does less than before.

All other failing cases are work that is still to do. They are in the report, and they do not fail the run.

## After a takeover

`cargo xtask compare check-takeover` shows whether an old installation gives the same answers after the change to Depaper ([#19](https://github.com/stokaro/depaper/issues/19), [#20](https://github.com/stokaro/depaper/issues/20), [#67](https://github.com/stokaro/depaper/issues/67)). It fills a new reference with the synthetic data and stops it. Then it starts Depaper on a copy of the files, with the same secret key, and runs all cases that only read. With SQLite, the copy has the database too. With PostgreSQL and MariaDB, Depaper uses the database of the reference. The command tries all three, and `--system sqlite`, `--system postgres` or `--system mariadb` selects one. `MARIADB_VERSION=10.11` selects another MariaDB. The reference needs the tables for time zones of MariaDB, and Depaper must not. So the command empties them before Depaper starts. It needs Docker and about five minutes for each system. The reports are in `target/comparison/takeover-sqlite` and so on.

The command also compares the number of objects. It asks both servers for every list of the API that Depaper has, for example `/api/users/`, and fails if a number is different or 0. A new list needs no work here, but the synthetic data must have an object for it. Only `/api/processed_mail/` can be empty, because the suite has no mail server.

This proves that the takeover loses no object of these kinds and that the fields in the cases are the same. It does not prove anything about kinds without a list in Depaper, for example OCR templates today. It also says nothing about fields that no case reads, and nothing about an installation with other data than the synthetic one.

A case that only reads and is in `passing.txt` must also pass here. `comparison/passing-takeover.txt` has the cases that pass only after a takeover, for example because they need a task or a file of the old installation. Run the command with `--accept` before the review of each change of the API or of the takeover, and look for lost cases in its output. The weekly run fails for a lost case, but not for one that is missing in the list.

## After an update

`cargo xtask compare check-update` shows whether a new version goes on with the data of an earlier one. It fills the earlier Depaper with the synthetic data and stops it. Then it starts this version on the same files and the same database, and compares both:

- All cases that only read must pass as in `passing.txt`.
- Each list must have as many objects as before.
- No table may have fewer rows than before, and no column fewer values. More is allowed, because a start adds tasks, for example.
- Each file of a document must still be there with the same content.

Then it does the same with a second installation that has more: a second factor, choices of a user, settings of the server, and a document with two files and a note. `comparison/update/before.yaml` adds them, and both versions get the requests in `comparison/update/questions.yaml`. Each field of the first answer must be in the second one with the same value.

If a migration takes something away on purpose, add the table or the column with the reason to `FEWER` in `comparison/src/update.rs`.

```sh
tools/earlier-version.sh v0.3.0 target/earlier      # build the earlier version, here from a tag
cargo xtask compare check-update --from target/earlier --system sqlite
```

The command needs the program `sqlite3`. Without `--system`, it tries SQLite, PostgreSQL and MariaDB one after the other. It starts the two servers with Docker, in the same way as `check-takeover`. The reports are in `target/comparison/update-sqlite` and so on.

The weekly run and each release start from the previous release. As long as there is none, they start from a commit of 2026-12-29 whose database has other tables. If the earlier version does not take a part of the synthetic data, the command names it and fails.

The command prints the tables without a row, because it says nothing about them. It also does not see a value that is still there and has become wrong, if no case and no question reads it. An example is the password of a mail account: no answer has it.

## After an import

`cargo xtask compare check-takeover --from-export` fills a fresh SQLite reference and runs its `document_exporter`. An empty Depaper installation with its own secret key runs `document_importer` on those files. It has no access to the old database or media directory. The suite asks for new tokens with the exported users and passwords. It runs all cases that only read, with the time limits of the filters at the millisecond precision of the export.

The export leaves out the task list, including the last file check. The suite requires an empty task list and compares the counts of the other lists as it does after a takeover. It reports every difference, including those for the missing tasks, in `target/comparison/import-sqlite`.

The weekly job checks the cases in `comparison/passing-import.txt`. A case that used to pass must still pass. Run the command with `--accept` to add new passes. Review the report before committing the list.

## Add a case

1. Write it in `comparison/cases/<area>.yaml`.
2. Run `cargo xtask compare record --changed --keep`. It records the new cases and the ones that you changed, and nothing else. Docker must run. A new reference takes a minute, and `--keep` leaves it for the next command. A case that only reads needs a reference that no other case has changed, so the suite starts a new one if it must.
3. Read the change in `comparison/recorded/`. It must show only what the case is about, no text of the reference beyond names of the contract, and nothing that changes with each run. Add a rule to `comparison/rules.yaml` if it does.
4. Run `cargo test -p depaper-comparison`. Its tests give wrong answers to the cases, see [Cases that find mistakes](#cases-that-find-mistakes).
5. Run `cargo xtask compare check <area>/ --accept` if Depaper has the function already.

A case is a list of steps. The short form of a step is a method and an address:

```yaml
- case: list                      # tags/list, for the user admin and the API versions 9 and 10
  steps: [GET /api/tags/]

- case: filter                    # one case for each step
  as: [admin, viewer]
  version: 10
  only: [count, "results[].name"] # compare only these fields of an answer without an error
  each:
    - GET /api/tags/                # the list without a filter, for the comparison
    - GET /api/tags/?name__icontains=a
    - GET /api/tags/?name__icontains=nothing

- case: rename                    # one case, the steps run in this order
  steps:
    - request: POST /api/tags/
      json: {name: New, parent: "{tag.travel}"}
      name: tag.new               # later steps can use {tag.new}
    - {request: "PATCH /api/tags/{tag.new}/", as: viewer, json: {name: x}}
    - DELETE /api/tags/{tag.new}/
```

Quote a request in `{ }` if its address has a name in it.

| Key of a step | Meaning |
| --- | --- |
| `request` | Method and address. Spaces and quotes are encoded, `%`, `&`, `#` and `+` are not. |
| `as` | Another user than the one of the case. `nobody` sends no credential. |
| `headers`, `json`, `form`, `multipart`, `text` | The request. In `multipart`, `"@upload"` is a file of `data/documents.yaml`, and an object describes a [file of the case](#files-to-upload). A list sends a part several times. |
| `name` | A name for the `id` of the answer, or names with paths: `{document.new: "results[0].id"}`. If the value is a time, `{added.new:date}`, `:year`, `:month` and `:day` are parts of it. |
| `until` | Repeat until a field has one of these values: `{"results[0].status": [success, failure]}`. |
| `only` | Compare only these fields. `record` refuses a field that the answer of the reference does not have. |
| `exact_text` | Compare the words of an error message too. See [Texts](#texts). |
| `sign_in` | Signs a user in on the web page. Then `{cookie.<user>}` and `{csrf.<user>}` exist. |
| `listen`, `heard` | `listen` opens the live connection of a user who signed in, or tries it as `nobody`, with other `headers` if the step has them. The status is 101, or the one of the refusal. `heard` compares the messages since then. `until` names the last one. |
| `files` | Compares the names, sizes and checksums of the files below a folder of `media` or `export`, or in `consume`. For `export-zip/backup.zip` the target must contain just that ZIP. The suite compares its members as it would the files in a folder export. |
| `records` | Compares the form of the records in an [export](export.md): `export`. It has the types, their fields and the kinds of the values, and never a value, because an export has passwords. |
| `put`, `take` | `put` puts a [file](#files-to-upload) into the consumption folder, and `take` removes one by its name. A file that cannot be imported stays there, so take it out at the end of the case. |
| `run` | Runs a maintenance command such as `document_exporter ../export`, and compares its exit code. Nobody sees what it prints. |
| `settings` | Settings such as `PAPERLESS_FILENAME_FORMAT` that only the command in `run` has. The server keeps its own. |
| `variables` | Compares the variables that the scripts before and after an import got: `after-import/{task.new}`. |

Rules for cases:

- Both servers have a mail server that takes every mail and has one empty mailbox. `compose.yaml` has the one of the reference, and `src/post.rs` the one of Depaper. A case names the mailbox with `{mail.host}`, `{mail.port}`, the user `archive` and `{password.mailbox}`. No case looks into a mail.
- A case that changes something undoes it. Otherwise the next cases see other data, and a case recorded alone has another answer than in a full run. `record` compares all objects before and after each case, and names what a case leaves behind. If something cannot be undone, use a document of the case.
- The cases that only read run first, so they see the synthetic data as it was created.
- Compare lists of a filter with `only`. A new field then changes one recording and not a hundred.
- After a request that starts a task, wait with `until` and compare `results[].status`. Otherwise success and failure look the same.
- A request that makes the reference fail with a status of 500 or more cannot be a case. Its behavior is not a contract.

### Cases that find mistakes

A case is only worth something if a wrong answer fails it. `comparison/tests/mistakes.rs` plays the recorded answers back with mistakes, and fails when no case finds one of them:

- The server ignores a parameter. So each filter needs the same request without it, and a value that only a part of the objects has. `/api/tags/?is_root=true` proves nothing if all tags are roots.
- The server ignores an order. So each value of `ordering` must give another list than the request without it. If it is the usual order of the list, add the opposite one.
- The server answers a change with the new values, but does not keep them. So read the object again after a `PATCH` and a `PUT`.
- A filter finds nothing. So one value must find something.
- `gt` includes the limit, or `gte` does not. So take the value of an object as the limit. For the times of a run, `data/objects.yaml` gives names to some of them, such as `{added.contract}`.
- `istartswith`, `iendswith` or `iexact` work like `icontains`. So use the same letters for all of them, and letters that one object has at the begin and another one in the middle.
- A time does not belong to the run, or the server does not renew it.
- A task fails or never ends, or the files in a ZIP file are different.

If a parameter cannot be shown, add it to `EXEMPT` in this file with the reason.

### Files to upload

A file that only one case needs belongs into this case, and not into `data/documents.yaml`:

```yaml
- case: two pages
  version: 10
  steps:
    - request: POST /api/documents/post_document/
      multipart: {document: {file: invoice.pdf, pages: ["First page", "Second page"]}}
      name: {task.new: $}
    - request: GET /api/tasks/?task_id={task.new}
      until: {"results[0].status": [success, failure]}
      only: ["results[].status"]
```

The ending of `file` decides the type: `pdf`, `txt`, `csv` or `svg`. A text file has one page. `{file: scan.pdf, from: scan-gray.pdf}` takes a document of `crates/test-documents`, for example a scan.

### Two pull requests at the same time

Each recorded case has a checksum of its steps, of the files that it uploads, and of the synthetic data. An answer is valid as long as this checksum is right, so a new case or a new file never touches the recordings of other cases. What this means for two branches that both add a file, a case and passes:

| File | Conflict | What to do |
| --- | --- | --- |
| `cases/<area>.yaml`, `data/documents.yaml`, `rules.yaml` | only when both add lines at the same place, so put a case beside a similar one and not always at the end | Keep both. Git shows lines that both cases share only once, so copy them. |
| `recorded/<area>.json` | only when the new cases are neighbors in the file | Take one side, for example with `git checkout --theirs`, and run `record --changed`. It asks only for the cases that this side does not have. |
| `passing.txt` | never in a local rebase, Git keeps the lines of both | Nothing. If GitHub shows a conflict, rebase locally. If a case passes only with both changes together, the next pull request adds it with `--accept`. |
| `data/objects.yaml` | when both add an object at the same place | Keep both, and record all cases again. |

So do not change `data/objects.yaml` for one case. All answers depend on it, because a new tag is in each list of tags. Create the object in the first step of the case and delete it in the last. A pull request that needs a change of `data/objects.yaml` should come alone and be merged soon.

A change of `rules.yaml` does not change the checksums. `cargo test -p depaper-comparison` names the cases whose recorded form does not follow the new rule. Record these.

## Synthetic data

`data/objects.yaml` creates users, documents and one or more objects of each kind. Its steps are cases too. `data/documents.yaml` has the texts of the files, and the suite makes the PDFs from them. All names and texts are invented, and the same files always give the same data. The users are:

| User | Rights |
| --- | --- |
| `admin` | superuser |
| `editor` | may see, add, change and delete most things |
| `viewer` | may only see, member of the group `accounting` |
| `stranger` | has no permission at all |
| `inactive` | cannot sign in |

Passwords are new for each run. `{code.<name>}` is the code of an authenticator app with the secret `{secret.<name>}`, and `{used_code.<name>}` is the code that was sent before.

A case that uploads a file removes the document at its end, also from the trash.

## Recorded answers

Two servers never give the same bytes. `rules.yaml` says for each field what may differ, and why: an ID becomes the name of the object, such as `{tag.invoice}`, or `{tag.?}` when the case has no name for it. A list without an order is sorted. The words of error messages become `<text>`, because they belong to the reference. A value that does not have the expected form or type stays as it is, and the difference shows.

A time must have the right form and belong to this run. It becomes `<local time>` if it is older than the case and `<local time of this case>` if the case made it. A time in the future also gets the number of days, as in `<local time of this case in 30 days>`. The clock of the server may differ, the suite measures that. A time from another year stays as it is and fails the case.

A ZIP file becomes a list of its files with their names, sizes and checksums, and whether they are compressed. The order in the ZIP file and its times are not compared. Bytes after its end are an error.

### Texts

The words of errors are not compared. Clients cannot rely on them, because the reference translates them into the language of the header `Accept-Language`. Depaper writes its own, in the language of the cookie or of the same header. The suite sends no header, so it sees the English ones. There are two exceptions so far, and `exact_text` or a rule compares them:

- `POST /api/token/` for a user with a second factor. The text is the only sign that the client must ask for a code, and not for another password ([#24](https://github.com/stokaro/depaper/issues/24)).
- The sentence about a new document in the tasks of version 9, which contains its ID ([#111](https://github.com/stokaro/depaper/issues/111)).

The issues about documents ([#90](https://github.com/stokaro/depaper/issues/90) to [#100](https://github.com/stokaro/depaper/issues/100)) name no other text that a client reads. If you find one, add `exact_text` to its case and name the client.

### No source of the reference

The suite keeps lines of the source of the reference away from everybody who works on Depaper:

- The answer for a failed task has a field `traceback`, and the record of a mail in `/api/processed_mail/` can have a trace in its field `error`. Both are replaced when the answer arrives, before anything is written or shown. A trace in any other text cannot be recorded.
- The body of an answer with a status of 500 or more is dropped, and an HTML page becomes `<page>`.
- A command that runs in the container prints to nowhere.
- `check-takeover` copies the database file and nothing else from the data folder.
- Never read the logs of the reference or its database, and do not open a shell in its container.

## Deliberate differences

`differences.yaml` lists where Depaper differs on purpose. Each entry has a case (`*` stands for any text), a field, the value in the reference, the value in Depaper, the issue with the decision and a reason. A value that is left out means that the field is not there. The entry allows only this pair of values, so another change of the field is still found. If `only` names the field in the case, its whole name is one key: `body["results[].document_count"][6]`. `check` fails if no case needs an entry, because the entry then says something wrong, or its field has a mistake. It counts the cases that fail for another reason too. A run with a filter does not check this. The report shows all entries, and the migration guide ([#74](https://github.com/stokaro/depaper/issues/74)) uses them.

When a difference depends on permissions, put the full name from the report in `case`, for example `tasks/list (admin, v10)`. This matches exactly one user and API version. A pattern with `*` still matches only the case name without the user and version.

## Search

Two search engines cannot give the same scores. `data/corpus.yaml` describes 623 documents and more than 250 queries, and the names of these cases begin with `corpus/`. This part has its own server, because the documents would change the other cases. [search-engine.md](decisions/search-engine.md) has the rules for an equal result. Add a query to the group that fits, and run `cargo xtask compare record corpus/`.

Some documents have a date that counts back from the day of the run, for queries such as `created:[-1 week to now]`. So a reference that `--keep` left is good for this part only until midnight in its time zone. Run `cargo xtask compare stop` after that. The queries in `near` have [typing errors](search.md#typing-errors). They come last, after a new start of the server with `PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD`.

This part imports all documents each time, and its CI job ends after 15 minutes. The suite gives the import eight minutes and then fails with a message. That is less than a second for each of these short texts. The imports of the other cases took between 0.06 and 3.1 seconds in a debug build, with a median of 0.08 seconds. Most of them are short texts, and the slow ones are scans. If Depaper cannot keep this time one day, move the job from `ci.yml` to `comparison.yml`, which runs every week.

## Docker on another computer

The suite uses the current Docker context. The port of the reference is bound to `127.0.0.1` of the computer with Docker, so forward it:

```sh
export DOCKER_CONTEXT=my-server
ssh -N -L 18017:127.0.0.1:18017 -L 18018:127.0.0.1:18018 \
  -L 18019:127.0.0.1:18019 -L 18020:127.0.0.1:18020 my-server &
cargo xtask compare record tags/ --keep
```

`REFERENCE_PORT` changes the first port. The search part uses the next one, and `check-takeover` the two after it, for the reference and for its database server. `REFERENCE_PROJECT` changes the name of the Docker Compose project. Two people who share a computer need both.

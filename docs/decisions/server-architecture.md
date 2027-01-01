# Server architecture and process model

Issue: [#14](https://github.com/stokaro/depaper/issues/14). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

## Decision

Depaper is one program, `depaper`. Its server is one process with an asynchronous HTTP part and a limited number of worker threads. Background work waits in a table of the database. There is no message broker.

The same program can later start only the web part or only the workers, for installations that spread over several containers. It also contains the maintenance commands.

Code that can crash or grow without limit does not run inside the server process. This covers OCR programs, office converters and every decoder written in C or C++. Each of them runs as a short-lived child process with limits.

What exists now: the server with its [settings](../settings.md), the three database systems with their migrations, the takeover of an old installation from PostgreSQL and SQLite, the sign-in with accounts and permissions, the [import](../imports.md) with text recognition, the API for [documents](../documents.md), their files and labels such as tags, the [search](../search.md), and the first pages of the web interface. Everything else on this page is the plan for the issues that are named.

## Options

| Option | Result | Reason |
| --- | --- | --- |
| A: one process with worker threads | chosen | Least memory and one thing to operate. An idle server with SQLite needs 9 MB (release build, macOS). |
| B: one program that starts processes of itself for web, imports and schedule | rejected | It separates failures better, but the dangerous work is in child processes under option A too. Every more process needs its own connections, caches and signals. |
| C: separate services, as in the reference | rejected | It needs a broker and a supervisor in the container. Most installations are one container on one machine. |

| Option for the queue | Result | Reason |
| --- | --- | --- |
| Table in the database | chosen | An upload and its task are saved in one transaction, so none of them is lost. A backup of the database contains both. |
| Broker from existing compose files | rejected | It is a second place for data, and tasks can disappear when it restarts without a disk. The settings of the broker stay valid and have no effect, see #69. |

## How the architecture meets the needs

| Need | How |
| --- | --- |
| One container, one port, 1 GB of memory | One process and one listener. The number of workers and of child processes has a limit that depends on the machine (#182). Ptah runs only at the start, before the first worker, and then ends. It needs about 90 MB. |
| Web interface, API, share pages and live messages from one address with an optional path prefix | One router in `depaper-http`. The prefix is one setting that the router and all generated links use, see [reverse-proxy.md](../reverse-proxy.md). |
| A long OCR run does not slow down sign-in, lists or search | OCR runs in child processes with a lower priority. Other blocking work runs on its own threads and never on the threads that answer requests. One number limits the child processes that run at the same time for documents. Short work, such as the type of an upload or a preview, has a small limit of its own and does not wait for them. |
| A crash of an OCR program or a damaged PDF ends one task | The child process ends and its task gets an error. The server does not share memory with it. |
| An accepted upload survives a restart | The answer is sent after the file is in the storage area for imports and the task is committed. Running work is claimed with the identity of the process. When this process is gone, the record is closed, and the import starts again under a new record, see "Interrupted work" (#39, #40). |
| Schedules run once, also with two containers | Each job has one row with the last time that was given out. The process that moves this time forward runs the job, under a lock of the database (#112). |
| Maintenance commands work while the server runs | They are subcommands of the same program and use the same database rules. SQLite allows several processes, because all of them use the write-ahead log and wait for a lock (#71). |
| Progress reaches the right browser within a second | A worker writes an event with its recipient. In one process a notification wakes the connections of the user at once. A web process without workers reads new events every 500 ms (#83, #113), see [live-connection.md](../live-connection.md). |
| Later desktop and mobile applications | They are clients of the same API. The server has no function that only a browser can use. |

## Crates

| Crate | Responsibility | State |
| --- | --- | --- |
| `depaper` (in `apps/depaper`) | The program: commands, logging, signals, and the connection of the other crates | started |
| `depaper-database` | Connections to the three systems, statements, transactions, schema and migrations | started |
| `depaper-http` | Router, authentication of requests, API versions, translation between JSON and the rules | started, delivers the web interface |
| `depaper-core` | Documents, tags, users and the other objects, with their rules and permissions, and the [import](../imports.md) of new documents. It has no HTTP and no JSON of the API. [api-resources.md](../api-resources.md) shows how to add a kind of objects | started, with accounts, documents and labels such as tags |
| `depaper-config` | All settings with their names, defaults and files | started, most settings have no effect yet |
| `depaper-mail` | Mails to an SMTP server, see [mail](../settings.md#mail). It knows no accounts and no documents | started, used for the mails about accounts |
| `depaper-tasks` | Queue, claims, schedules and progress | started. The messages about the progress are in `depaper-core` |
| `depaper-storage` | Files of documents: names, checksums, moves, trash | started |
| `depaper-file-names` | The language of the templates for [file names](../file-names.md), and the rules for a name. It knows no files and no database | started |
| `depaper-dates` | Finds the [printed date](../imports.md#the-date-on-the-paper) in a text, with the names of months in all languages. It knows no documents and no database | started |
| `depaper-child` | Child processes with limits, for documents and for templates. It knows neither of them | started |
| `depaper-processing` | OCR, conversion, thumbnails | started, see [document-engines.md](document-engines.md) |
| `depaper-office` | Connects the worker to Uturis and ArcForge and formats the list of losses. See [office-files.md](office-files.md). | built |
| `depaper-search` | Full-text index and query language, see [search.md](../search.md). It knows no permissions and no database | started, without similar documents (#208) and completion of words (#137) |
| `depaper-texts` | The texts that a person reads in an answer, in all languages, and the choice of the language | started, English and German |
| `depaper-takeover` | Reads an existing database of the reference, see [takeover.md](takeover.md) | started |
| `depaper-archive` | Reads and writes ZIP files. It knows no documents and no permissions | bulk downloads (#95), share link bundles (#188), restores (#144) and ZIP exports (#534) use it |

A crate is added when it has content. The dependencies go one way: `depaper-http` and the commands call `depaper-core`, and `depaper-core` calls the database, the queue and the storage.

## Rules for all parts

**HTTP.** axum on hyper, with tokio as the runtime. axum has no macros of its own for routes, uses the types of the `http` crate, and has WebSocket support. actix-web is as capable but has its own runtime layer. Work with hyper alone would mean to write a router.

**Blocking work.** The threads of the runtime only wait for input and output. File hashing, compression, search index writes and image work go through one function with a limit for simultaneous jobs. A queue without a limit is not allowed.

**Permissions.** The rules are in `depaper-core`, once. A function that reads or changes an object takes the acting user, and there is no function without it for the API. The system itself is a user of its own kind, for schedules and commands. A list gets the rule as a part of its query, so that counts, pages and lists of IDs agree. The query in [database.md](database.md) shows it. The API, workflows, commands and the search all use the same functions.

**Errors.** Libraries return typed errors (`thiserror`). The program adds context with `anyhow` and prints the chain of causes. An error that the user can correct has a type of its own and becomes an answer with a field and a message. Every other error becomes a general answer, and the reason is only in the log.

**Logging.** `tracing`, to the standard error output and to the [log files](../logs.md). Fields carry IDs, never passwords, tokens or the text of documents. Passwords have a type that hides them in debug output. A library writes only warnings and errors, because staff reads the files.

**External programs.** One module starts all of them:

- by a path and a list of arguments, never through a shell
- with an empty environment plus the variables that the program needs
- in a private temporary directory, with no input, and with an upper limit for the output that is kept
- in a process group of its own. A time limit, a canceled task or the end of the server kills the whole group.
- with a limit for memory and for processor time, set by the operating system
- without a core dump when it ends badly, because its memory contains the document. The limit for the dump is 1 and not 0: Linux ignores 0 when it gives dumps to a program such as `systemd-coredump`.
- under a limit for simultaneous child processes: one for whole documents, and a small one for short work
- without rights on the network and on other files. A fault in a library then stays inside this one document.

**The rights of a child process.** It reads the file of a stranger, so it gives up its rights before it becomes the wanted program, and the programs that it starts have none either. Two parts of Linux do it without root. They work in a container with the usual profile of Docker, and in the [other places that we tried](#where-a-child-process-gives-up-its-rights).

- [Landlock](https://docs.kernel.org/userspace-api/landlock.html) is for files. The process reads the programs and the data of the system, fonts, languages, and its document. The list of these places has no `/opt`, because an installation without a container can have its documents there. If the data or the documents are at a place of the list all the same, the log says so at the start. The process writes only into its own folder, and starts nothing from there. A link from there to another place is refused, because the server reads the results. Landlock also refuses TCP connections and signals to other processes, if the kernel is new enough.
- seccomp refuses each new socket, changes of another process, such as its limits, and calls that change a file by its path. It also refuses changes of the permissions and the owner of an open file: for these, the right to read is enough, so a program could close the original for the server. One change of the permissions gets the answer that it has worked, and nothing happens: ArcForge sets the mode 0700 of its own folders once more, although they have it already. Landlock does not know these calls, or only on a newer kernel. It is a short list of refused calls, because a list of allowed ones would break with the next version of a library. A refused call gets the error `EPERM`, and the program goes on if it can.

One thread of the server takes the filter of seccomp once, and starts all child processes. They get the filter from it. When each process took a filter of its own, an import of a small PDF needed 5 to 6 ms more processor time, because the kernel has to make a program of each filter and tell all processors about it. If this thread ends, each child process takes the filter itself, as before. No other program may start from this thread, because a script of the user can need the network. The rights on files are different for each process, so each one gives them up itself, which needs about 0.2 ms.

The crates are `landlock` (MIT or Apache-2.0) and `seccompiler` (Apache-2.0 or BSD-3-Clause). Both have a safe interface. The kernel has Landlock since version 5.13, and a system can turn it off. Then documents are still imported, and the log says at the start what is missing. The names of files are not in the arguments of the process, because everybody on the computer can read these.

The processes that answer questions, one for templates of file names and one for the expressions of rules, may use no file at all. They give up their rights before the first question. Threads that began earlier would keep theirs, so such a process ends with an error if it has one.

The original is only read. qpdf gets it as a link in a folder of its own. The working folder has no link to it, because every program of the task may write there.

The module is the crate `depaper-child`. A program that is about to start cannot set its own limits without `unsafe` code, so Depaper starts itself first, sets the limits and then becomes the wanted program. The start of Ptah follows only the rules for arguments, environment and directory. On macOS there is no limit for memory, and the child processes do not end when the server is killed.

**One program.** `depaper serve` starts the server, `depaper migrate` only prepares the database. The maintenance commands become subcommands. The container can offer the command names of the reference as links to the same program, because the program can read the name that it was started with (#71).

**Archives.** Everything that writes or reads an archive uses the crate `arcforge-sdk`, by a decision of the owner. The places are export and import (#142, #144), bulk download (#95) and share link bundles (#188). ArcForge calls block and accept limits and cancellation, so they run as blocking work. A file is written to the temporary area and sent from there. Cargo pins the Git dependency to a fixed revision. For bulk downloads, `ZipWriter` accepts an open file and the name of each entry. Office files are ZIP containers too. The libraries that read them unpack them in the child process, and [office-files.md](office-files.md#files-made-to-break-the-converter) has the reason.

**Interrupted work.** A record in the status `started` whose process is gone gets the status `failure`, with the reason that the server stopped. No record stays in `started`. A server shows with a lock in the database that it runs. When the lock is gone, another server waits 30 seconds before it takes the work over, because the first one may have lost only its connection. A server whose computer lost its power does not close its connections. So the database ends a transaction that is silent for one minute, and its locks with it. [imports.md](../imports.md#a-stop-at-any-moment) has the details.

- If the work was an import, it starts again under a new record. This holds for uploads, mails and the consumption folder. Closing the old record and adding the new one is one transaction. The file stays in the storage area for imports until the new import has ended.
- One import has at most three attempts. A file can end the whole server, for example when the container runs out of memory, and without a limit it would do so at every start. The record has the number of the attempt, and every end of the server during the import counts, also a normal stop. When the third attempt is interrupted, its record is closed as `failure` and no new one follows.
- The file is kept then. The reason in the record says that the server ended three times during this import, and names the place of the file. The user sees the record in the list of tasks like every other failed import. A file from an upload or a mail stays in the storage area for imports, and Depaper does not delete it. A file in the consumption folder stays there, and the watcher does not import it again at the next start, only when its content changes or when it is put into the folder again (#106).
- While an import has its second or third attempt, no other import runs. Otherwise a file that ends the server would use up the attempts of the files beside it.
- The step that creates the document and the status `success` of the record are one transaction. So an interrupted record never has a document, and the repeated import does not create a second one.
- A new reading of a document and the ZIP file of a [bundle](../share-links.md#bundles) are repeated in the same way, because a user waits for the result, and a second try does no harm.
- Other kinds of work are not repeated by themselves. Scheduled work runs again at its next time, and a user starts a bulk change again.
- Work in the status `pending` did not begin. It keeps its record and waits for a worker.

**Stop.** After SIGTERM or SIGINT the server accepts no new connections. Running requests, background work and the end of the database connections get eight seconds together, and then the program ends without waiting for them. Background work gets four of them. An import that needs longer counts as interrupted. Docker allows ten seconds. The exit code of `depaper serve` is 0. `depaper migrate` ends with an error when a signal comes before the database is ready. The end can cut off a function on another thread at any point, so no function may leave files or rows that the next start cannot handle. A signal during a migration is safe, see [database.md](database.md).

## Where a child process gives up its rights

[#64](https://github.com/stokaro/depaper/issues/64) asked which walls are possible in a container without root, on all platforms. On 2027-01-01, a small program with the code of `depaper-child` ran in each of these places. It gave up its rights, and then tried to read a file of another folder and to open a connection.

| Place | amd64, Linux 7.0 (Ubuntu) | arm64, Linux 7.2 (OrbStack) |
| --- | --- | --- |
| Docker 29.7 and 29.8 with the usual profile, as root and as another user | both refused | both refused |
| The same with `--read-only`, `--cap-drop ALL` and `no-new-privileges` | both refused | both refused |
| Rootless Docker 29.10 | did not start, see below | both refused |
| Rootless Podman 6.2 | did not start, see below | both refused |
| Kubernetes 1.36 (k3s), a pod under the policy `restricted` with the profile `RuntimeDefault` | both refused | both refused |
| A systemd 257 service with the settings of [`depaper.service`](../../install/systemd/depaper.service) | both refused | both refused |

Rootless Docker, Podman, Kubernetes and systemd ran inside a privileged container for this trial, and not on a machine of their own.

So Landlock and seccomp work in each place that we tried, without an option for the container. Landlock had version 8 of its interface on the first kernel and version 10 on the second one.

**Namespaces are no alternative.** The same program tried to make a user namespace, which a process without root needs for a network or a file system of its own. Docker and Kubernetes refuse it on both platforms, and rootless Docker on arm64. Podman and systemd allow it on the arm64 machine. On the Ubuntu host, the systemd service could not make one either. AppArmor refuses it there to programs without root (`kernel.apparmor_restrict_unprivileged_userns`). Rootless Docker and rootless Podman need one themselves and did not start there, so the two rows have no result for amd64. A wall of this kind would be missing in most installations, so Depaper does not use one.

A kernel without Landlock, or a profile that forbids it, leaves the files open. gVisor and other kernels were not tried. In such a place, `depaper check` and the start of the server say what is missing. CI tries the image on amd64 and arm64 for each pull request: as another user with a read-only system, and with a profile that forbids both parts. It also looks for the warning in the log of the systemd service, which runs on the machine itself there.

## What this makes harder

- A defect that ends the process ends web and workers together. The container restarts, and tasks continue. Rust code without `unsafe` and child processes for foreign code make this rare.
- The database has more small writes than with a broker. The queue is one row for each document, plus progress.
- Two web containers with SQLite on a network file system are not supported, because file locks are not reliable there. PostgreSQL and MariaDB are the systems for that.

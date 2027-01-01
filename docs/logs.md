# Log files

Depaper writes three log files. An administrator reads them on the page "Logs" or through the API, and other programs can read them in the data folder. The names and the form of a line are those of paperless-ngx.

| File | Name in the API | Content |
| --- | --- | --- |
| `paperless.log` | `paperless` | the server, sign-ins, imports, the search, and everything that is not in the other two |
| `mail.log` | `mail` | the fetching of mail |
| `celery.log` | `celery` | the queue of the background tasks. Depaper has no Celery, but clients know this name. |

A log without a line has no file yet, so the list in the API is shorter on a new installation. When an import or the fetching of mail fails, the reason is in the log of this work, and not in `celery.log`.

The server and the maintenance [commands](commands.md) write these files. `check`, `old-database` and the steps of the container before the server write only to the console, which is the standard error output. If a mistake stops the start, only the console has it too.

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_LOGGING_DIR` | `log` in the data folder | The folder. Depaper creates it if it is missing. |
| `PAPERLESS_LOGROTATE_MAX_SIZE` | `1048576` | The most bytes of one file. With 0, a file has no limit. |
| `PAPERLESS_LOGROTATE_MAX_BACKUPS` | `20` | How many older files stay for each log. With 0, only the current one exists. |

A line that does not fit into the file anymore begins a new one. `paperless.log` becomes `paperless.log.1`, the former `.1` becomes `.2`, and so on. The oldest one goes away. With the default, the three logs together need at most 63 MiB.

`PAPERLESS_DEBUG` changes only the console. The files always have the most detailed messages.

The folder must not be a place for new documents. Depaper stops at the start if the consumption folder leads there.

## A line

```text
[2026-12-22 17:50:12,201] [WARNING] [paperless.auth] a message
[2026-12-22 17:50:12,201] [INFO] [paperless.consumer] [1f0c2d3e] a message file="a.pdf"
    a further line of the same message
```

1. The time in the zone of `PAPERLESS_TIME_ZONE`, with milliseconds behind a comma.
2. The level: `DEBUG`, `INFO`, `WARNING` or `ERROR`.
3. The source.
4. The first eight characters of the ID of the background task, if the message belongs to one. All lines of an import have the same.
5. The message, and values with their names.

A further line of a message begins with four spaces. A control character stands there in a readable form, such as `\r`. So nobody can write a line that looks like another message, for example with the name of a file. A backtick stands only in the lines of `paperless.auth`, and is an apostrophe in all others. A filter that looks for a failed sign-in finds the address between two backticks. No other line has one.

These sources stay the same, so other programs can look for them. All others can change with each version.

| Source | Messages |
| --- | --- |
| `paperless.auth` | failed sign-ins, with the address of the client. The published filters for fail2ban read them. Also each new password, mail address and API token of an account, each second factor that is turned off, and each removed link to an identity provider: who did it, for whom, and from which address. |
| `paperless.consumer` | the consumption folder and the imports |
| `paperless.mail` | the fetching of mail |
| `paperless.tasks` | the queue |

## Who can read them

**Only an account with the mark "staff" reads the log on the page or through the API.** The right `view_system_monitoring` is not enough, and a superuser without this mark cannot read it either.

Give this mark only to people who may know something about all documents. The log has names of files, titles, names of tags and users, addresses of clients, and folders of the server, also from users who have not shared their documents.

These never get into the files: passwords, tokens, links for a new password, what Depaper sends to a mail server, and the text of a document. CI [looks for the secrets of all tests](security.md#secrets-in-logs-and-answers) in them. Libraries write only warnings and errors there. A line about a rule names the words of the rule that fit.

A failed sign-in names the user as somebody has typed it. A password in the wrong field is in the log then.

See [the sign-in log check](clients.md#failed-sign-ins) to verify which client address Fail2ban and CrowdSec read before you configure blocking.

## The page

`/logs` has a tab for each file. It shows the last 5,000 lines, or another number, with the newest one at the bottom. Each level has a color. Every five seconds, new lines come in, and a switch stops this.

If you scroll up, nothing moves. The new lines wait below, and a button leads to the newest one. The page shows only the current file. The older ones are in the folder.

## More than one server

Several processes can write to the same files, for example the server and a command. No line gets lost or mixes with another one. If two of them write while a file turns over, it can get some lines longer than its limit, and a line can be at the end of the older file.

This needs a folder with locks. A few network folders do not have them. Then give each server its own folder with `PAPERLESS_LOGGING_DIR`, because two servers that turn over the same file can lose an older one. The file `depaper.lock` in the folder is only for this lock. It is always empty.

Another program can rename, empty or delete a file. Depaper sees it and goes on with a new one.

## If the files cannot be written

A full disk, a missing right or a missing folder never stops the server. It goes on without the files, and the console says it once. When the file works again, its next line says how many messages are missing.

If the folder disappears while the server runs, Depaper does not create it again, because a network folder can be away for a moment. The files go on when it is back.

**Use a folder on a local disk.** A network folder that gives no answer and no error stops everything that writes a message, and so the server.

If a file cannot be renamed, it grows beyond its limit. The console says this too.

## API

| Request | Answer |
| --- | --- |
| `GET /api/logs/` | The names of the logs with a file, for example `["paperless", "celery"]` |
| `GET /api/logs/paperless/` | The lines of the current file, the oldest first |
| `GET /api/logs/paperless/?limit=100` | At most the last 100 lines |

`limit` must be a whole number from 1. Otherwise the answer has the status 400. An unknown name and a log without a file give 404. The older files are only in the folder.

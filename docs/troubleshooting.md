# Troubleshooting

Look for the message that you see, or for what does not work. The reasons are the ones that Depaper itself gives.

Three places say more about each problem:

- **Tasks** in the navigation has each import and each other background job with its result. The tab **Needs attention** shows the failures.
- **State of the server**, in the user menu and on the settings page, checks the database, the folders, the programs and the regular jobs. [System status](system-status.md) explains each entry.
- The **log** has the details that are not for everybody, such as folders and addresses. Administrators read it on the page [Logs](logs.md#the-page), and in the log of the container or the service.

On the server, `depaper check` looks for mistakes in the settings, the folders, the programs and the database. It changes nothing and can run beside the server. [Commands](commands.md#how-to-call-them) shows how to call it.

## Depaper does not start

The last lines of the log name the reason. With Docker Compose, run `docker compose logs --tail 50 webserver` in the folder of the installation. A Linux service has its log in `journalctl --unit depaper.service`. If the container starts again and again, the message is in the log each time. Depaper checks everything before it changes the database, so you can correct a mistake and start again. Lines with `ERROR` stop the start. Lines with `WARN` do not, for example `Depaper does not know these settings`, which is usually a spelling mistake.

| Message | What to do |
| --- | --- |
| `PAPERLESS_SECRET_KEY is not set` | Set it to a long random text, for example the output of `openssl rand -hex 32`, and keep a copy. For an existing archive, use the key that it had before. |
| `… is "…", but it must be …` | The value of this setting is wrong. The [index of the settings](settings-index.md) has the default and the possible values of each one. |
| `… names no file that Depaper can read` | A variable that ends with `_FILE` has a wrong path, or the user of the server may not read the file. See [secret files](settings.md#secret-files). |
| `the folder "…" is read-only` and other messages about a folder | The message names the setting of the folder. The user of the server needs the right to write to it. In the container, this is the user 1000 or the one in `USERMAP_UID`. See [user and folders](image.md#user-and-folders). |
| `PAPERLESS_OCR_LANGUAGE needs data for Tesseract that is not installed` | Add the language to [`PAPERLESS_OCR_LANGUAGES`](image.md#other-languages), or install its package on [Linux](linux.md#prepare-the-host). |
| `cannot connect to the … database` | Check the host, the port and the password in the [database settings](settings.md#database). In the container, a database that starts at the same time has 60 seconds to answer. |
| A message that names a version of paperless-ngx | The [migration guide](migration.md#versions) has the steps for each message. |
| `port is already allocated` or `address already in use` | Another program uses the port. Choose [another one](first-steps.md#if-port-8000-is-in-use), with Docker Compose as `DEPAPER_PORT` in the file `.env`. |
| `cannot find any original of this archive` | The media folder is not mounted, or the path is wrong. Do not create the folder by hand. See [a media folder without the documents](imports.md#a-media-folder-without-the-documents). |

On Linux without a container, the shell can say that `depaper` does not exist although the file is there. The [musl loader](linux.md#prepare-the-host) is missing then.

### The archive is empty after a change

Stop the server, and do not add documents. A wrong path or another database gives a new and empty archive, and the old one is still in its place. The lines `the archive is in` and `the folder for documents is` in the output of `depaper check` name what Depaper uses. With Docker Compose, the project name selects the volumes, so a command in another folder or with another name starts a second installation. Compare the mounts with `docker compose config`, and correct them.

## The page does not open

1. Ask the server itself, on its computer: `curl http://127.0.0.1:8000/healthz`. An answer with the status 200 says that the server and its database work.
2. If it answers there and not from another computer, look at the address that the port belongs to. The installer uses `127.0.0.1`, which only the same computer reaches. Use a [reverse proxy](reverse-proxy.md) for other computers.
3. If the page says that the request is bad (status 400), the name in the address is not one that the server accepts. Set `PAPERLESS_URL` to the address that you type into the browser, or add the name to `PAPERLESS_ALLOWED_HOSTS`. See [address and proxy](settings.md#address-and-proxy).
4. If only large uploads fail, or a page shows `The server does not answer`, look at the limits of the proxy. [When something does not work](reverse-proxy.md#when-something-does-not-work) has the usual reasons.

## Signing in does not work

| What happens | What to do |
| --- | --- |
| The first administrator cannot sign in | The settings create an account only under [some conditions](settings.md#first-administrator). A new value of `PAPERLESS_ADMIN_PASSWORD` does not change the password of an existing account. |
| Nobody knows the password anymore | Run `depaper changepassword <user>` on the server, or ask another administrator to set a new one. |
| The phone with the codes is lost | Use one of the recovery codes in place of the code. Without them, a superuser opens the user and chooses **Turn the code off**. |
| The pages refuse the right password too | After five wrong attempts, the account waits for five minutes. See [Sign-in](settings.md#sign-in). |
| "Your account does not have the right to use the web interface" | The user needs the right "View" for "Settings of the interface". See [users and rights](administration.md#users-and-rights). |
| The sign-in form comes back behind a proxy | The browser does not keep the cookie, or the server does not know the address. Set `PAPERLESS_URL`, and check [which headers count](reverse-proxy.md#which-headers-count). |

## A file was not added

![The page Tasks with a failed import and its reason](../screenshots/guide/failed-import.png)

The list **Import status** and the page **Tasks** have the reason for each file. The server [keeps the file](imports.md#the-file-after-a-failure) after a failure, so nothing is lost.

| Message | What to do |
| --- | --- |
| "Files of this type cannot be added." | [Imports](imports.md) has the formats. Depaper looks at the content and not at the ending of the name. |
| "The archive already has this file." | The same file is in the archive, and [`PAPERLESS_CONSUMER_DELETE_DUPLICATES`](imports.md#the-same-file-again) is on. The task has a link to the document. |
| "This file is already in the trash." | Restore the document there, or empty the trash and send the file again. |
| "Another document already has this archive serial number." | Change the number of one of the two documents, and send the file again. |
| "This file is larger than the server or its proxy allows." | Raise `DEPAPER_MAX_UPLOAD_SIZE` if you have set it, and the limit of the proxy. |
| "You do not have the right to add documents." | The user needs the right "Add" for documents. |
| "The connection was lost twice." | Send the file again with the button beside it. It is still added only once. |
| "The server had a problem with this file. Its log has the reason." | Search the log for the name of the file. |
| "The disk of the server is full." | The server takes no upload when less than 512 MiB are free. Make space, and send the file again. |
| `the file is damaged and cannot be repaired` | The file is not complete, for example after a broken download. Get it again from its source, or scan the paper again. |
| The task names a program, such as `tesseract` | The program is missing, or it needed more time than [`PAPERLESS_WORKER_TIMEOUT`](settings.md#imports) allows. |

**The new document is there, but something of the file is missing.** The task says what could not be read, for example a chart in an old table. The original is complete. See [office files](imports.md#office-files).

### A scan stays in the folder

Depaper deletes a file only after its import. A file that stays has one of these reasons:

- It is still new. Depaper waits until nobody has changed it for 5 seconds, and up to five minutes for a file [without an end](imports.md#a-file-without-an-end).
- It is in a subfolder, and `PAPERLESS_CONSUMER_RECURSIVE` is off.
- Its name has the ending of no known format, or a [pattern](settings.md#consumption-folder) leaves it out.
- The user of the server may not read or delete it. The log has a line then.
- The import has failed. The page **Tasks** has the reason.

[When a file stays in the folder](imports.md#when-a-file-stays-in-the-folder) has the details.

### Mail does not arrive

Open **Mail**, and use the test of the account. It says whether the password, the encryption or the server is the problem. Then look at the order and the age limit of the [rules](mail.md#rules), and at the [record of each mail](mail.md#what-the-record-says). Depaper reads each mail only once for a rule, also after a change of the rule.

## Search does not find a document

1. Search for a word of its title. If this finds the document, open it and look at **Content**.
2. If the text is empty or wrong, the text recognition did not read the page. Check the [language](settings.md#text-recognition), and choose **Read again** in the menu **Actions**.
3. If the text is right, look at [who can see the document](search.md#who-sees-what), at the filters of the list, and at the trash.
4. Right after a start, the server can still build the index, and the list says that the search can miss documents. **State of the server** shows when it is ready. `document_index reindex` [builds it again](search.md#a-new-index).

## Something happens late or not at all

| What | What to check |
| --- | --- |
| New documents get no tags | [Rules](matching.md) run only for new documents. [Automatic matching](automatic-matching.md#how-many-documents-it-needs) needs some documents without an inbox tag first. `document_retagger` applies the rules [to old documents](commands.md#apply-matching-rules-again). |
| A workflow does not run | Check that it is on, its trigger and its [filters](workflows.md#the-filters). Some actions wait for a [local approval](workflows.md#send-mail). |
| A scheduled workflow is off after a restore | This is on purpose, because the backup does not know what ran since. Count the documents that are due, and then [turn it on](workflows.md#run-a-workflow-on-a-schedule). |
| A file has no new name after a change of the template | The server [moves the files](file-names.md#when-files-get-new-names) when somebody changes a document. `document_renamer` does it [for all](file-names.md#all-documents-at-once). |
| A shared ZIP file does not open after the migration | Its content was never checked here. Look at [the bundle](share-links.md#after-the-takeover-of-an-old-installation), and build it again. |
| A share link leads to the sign-in page | The link has ended, or its creator may not see the document anymore. See [when a link works](share-links.md#when-a-link-works). |

## A document looks damaged

Run [the check of the files](file-check.md). It compares each file with the database and changes nothing. A missing original can only come back from a [backup](restore.md), so keep the last good backup until you have found the reason.

If only the preview, the archive file or the text is wrong, choose **Read again** in the menu **Actions**. The original stays as it is.

## Ask for help

[Questions](https://github.com/stokaro/depaper/discussions) and [reports of a problem](https://github.com/stokaro/depaper/issues/new/choose) are public. **Leave out documents, passwords, tokens and share links.** Use **Copy for an error report** in the state of the server, and look through a log before you attach it, because it has names and titles of documents. [Report a security problem](../SECURITY.md) in private.

# Questions and answers

## Before you start

**Can I use Depaper for my real documents?** Not as the only place for them. Depaper is in development, and there is no release yet. Try it with invented documents or with a [copy of an archive](migration.md), and keep the originals and a backup.

**What does it need?** A 64-bit computer with Linux, `x86_64` or `aarch64`, and [Docker](install.md) or the [Linux package](linux.md). One program does all the work, and SQLite needs no other service. A scan of 20 pages needed about 210 MB of memory in our trials. [Memory](image.md#memory) has the details.

**Does it run on Windows or macOS?** The container runs in a Docker engine for Linux containers, also in the one of a Mac. We do not test Windows, and there is no program for either system.

**Which files can I add?** PDF files, pictures, scans, texts, mails and office files. [Imports](imports.md) has the formats and the [limits](imports.md#limits).

**Does Depaper send my documents anywhere?** Not by itself. Text recognition runs on your server. External text recognition, language models and webhooks need settings and an approval on the server, and mail needs a mail server that you name. The [check for updates](api.md#check-for-updates) asks GitHub only if you turn it on.

**Are there applications for phones?** Not from Depaper. The web interface works on a phone. [Clients and tools](clients.md) lists the programs for paperless-ngx that we have tried.

## Documents

**Do I get back exactly the file that I sent?** Yes. Choose **Download** and **Original file**. Depaper never changes an original. The searchable PDF is a second file beside it. [First steps](first-steps.md#restart-and-check-the-original) shows how to compare the bytes.

**Where are the files?** In the folder `documents` of the media folder, the originals in `originals` and the searchable files in `archive`. The [names](file-names.md) follow a template if you set one. You can read and copy these files, but never rename, edit or delete them by hand, because the database has their names and checksums.

**Can I sort the files into folders of my own?** With a template such as `{{ created_year }}/{{ correspondent }}/{{ title }}`, for all documents or for a [storage path](file-names.md#storage-paths). [Try it](file-names.md#try-a-template) before you save it.

**I have added the same file twice. What happens?** Both stay, and each one names the other as a duplicate. With `PAPERLESS_CONSUMER_DELETE_DUPLICATES=true`, the second one is refused. See [the same file again](imports.md#the-same-file-again).

**Can I correct the recognized text?** Yes, in **Content** of the document. The search uses the corrected text, and the [history](documents.md#history) keeps the old one. A later **Read again** replaces it.

**Can I undo emptying the trash?** No. A document comes back while it is in the [trash](trash.md), for 30 days by default. After that, only a backup has it.

## People and access

**Who sees a new document?** The person who has sent it is its owner, and nobody else sees it unless a person or a workflow [shares it](administration.md#who-sees-a-document). A superuser sees every document. A document from the consumption folder has no owner, so every user with the right to view documents sees it.

**Can somebody without an account read a document?** With a [share link](share-links.md). Whoever has the link can read the file, until the link ends or somebody deletes it.

**How do I sign in with the accounts of my company?** With [OpenID Connect](settings.md#openid-connect-settings), or through a [proxy that signs people in](reverse-proxy.md#sign-in-at-the-proxy).

**Why can I not sign in to a program with my password anymore?** An account with a second step needs a code for each new token. Give the program the API token from [Your account](profile.md).

## The server

**How do I make a backup?** With [`document_exporter`](export.md#make-a-backup), while the server runs, or with a [copy of the stopped installation](restore.md). Keep `PAPERLESS_SECRET_KEY` too. A backup counts only after you have restored it once.

**Which database should I take?** SQLite is right for one server and a family or a small office. Take PostgreSQL or MariaDB if you have such a server anyway, or if several servers share one archive. An [export](restore.md#move-from-sqlite-to-postgresql) moves an archive from one to the other.

**What happens if I lose `PAPERLESS_SECRET_KEY`?** All documents and passwords of users stay. Everybody has to sign in again, and somebody has to enter the passwords of mail accounts and workflows again. See [Sign-in](settings.md#sign-in).

**Can I go back to an older version?** Only with the backup from before the update. The first start of a new version can change the database, and an older one refuses it then.

**Do I need Redis, Tika or Gotenberg?** No. Depaper has [no message broker](migration.md#the-message-broker) and reads [office files](migration.md#tika-and-gotenberg) itself.

**Does every stored setting or workflow action work?** Some are kept for the migration and have no effect. Check the [settings without an effect](settings-without-effect.md), the [workflow actions](workflows.md#the-actions) and [what does not work yet](migration.md#what-does-not-work-yet).

## Moving from paperless-ngx

**Can I keep my documents, tags, users and passwords?** Yes. The first start takes them over from the database, and the files stay where they are. [Migration](migration.md) has the steps and the exceptions.

**Can I go back?** Yes, as long as you keep the old database and its files. New documents and changes in Depaper are not there. See [Go back to paperless-ngx](migration.md#go-back-to-paperless-ngx).

**Do my scripts and apps go on working?** Most of them, because the API, the names of the settings and the commands are the same. Read the [API changes](migration-api.md), and try each program with a copy first.

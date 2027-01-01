# Administration

This page is for the person who looks after an installation. It has the regular work in the order in which it usually comes up, and links to the pages with the details.

## Before others use it

1. Install Depaper with [Docker Compose](install.md) or as a [Linux service](linux.md), and create the [first administrator](settings.md#first-administrator) at once. The first visitor of an empty archive can become its administrator.
2. Keep `PAPERLESS_SECRET_KEY` and the files of the installation in a safe place. Passwords of mail accounts cannot be read without this key.
3. Set the [languages of the text recognition](settings.md#text-recognition) and the [time zone](settings.md#time-zone) before the first documents come.
4. For other computers than the server itself, set up [HTTPS with a reverse proxy](reverse-proxy.md) and set `PAPERLESS_URL`.
5. Set up a [nightly backup](export.md#schedule-a-nightly-backup), and [restore it once](restore.md) on another machine.
6. Read [what protects an archive](security.md).

Run `depaper check` after each change of the settings. It names every mistake at once and changes nothing. With Docker Compose, it is `docker compose exec webserver depaper check`. [Apply changes to the service](install.md#change-a-local-approval) explains why a restart of the container is not enough for a changed environment.

## Users and rights

The page **Users and groups** has the accounts. A new account can do nothing at first.

- **Rights** open functions: view, add, change and delete for each kind of object. Without "View" for "Settings of the interface", the web interface does not open.
- **A group** gives its rights to all users in it. Give rights to groups and not to single users, so that you can see later why somebody may do something.
- **A superuser** may do everything and sees every document. Have two, so that one can help the other, and use an ordinary account for the daily work.
- **An administrator** who is no superuser sees the background tasks of all users and the log files. These have names and titles of all documents. This mark alone gives no right to manage accounts.

![The dialog for a new group with a table of the rights for each kind of object](../screenshots/guide/rights.png)

For somebody who only reads documents, give "View" for documents, for the labels and for the settings of the interface. To add and to label documents, give "Add" and "Change" for documents and "Add" for the settings of the interface too, because the interface stores the choices of the user there.

When somebody leaves, turn the account off with **Active**. Its documents stay, nobody can sign in, and its share links to single documents stop. Delete its [bundles](share-links.md#bundles) by hand. You can delete the account after you have given its objects to somebody else.

An account with an [identity provider](settings.md#openid-connect-settings) can get its groups from there. [New accounts](settings.md#new-accounts-and-forgotten-passwords) has the settings for a form where people register themselves, and for forgotten passwords.

### Who sees a document

A right opens the function, and the owner decides about the single document. Somebody sees a document if one of these is true, and if the account has the right to view documents:

- The document belongs to this user.
- The owner has shared it with this user or with one of the user's groups.
- The document has no owner. This is so for a file from the consumption folder, unless a [workflow](workflows.md#the-actions) gives it one.
- The user is a superuser.

**Owner and access** on the page of a document, or in the list for many documents, changes this. Only the owner and superusers can do that, also if somebody else may change the document. In **Settings**, each user chooses under **Permissions** who gets access to new labels and other objects. New documents do not follow this choice, so use a workflow for them.

Labels, saved views, mail accounts and workflows have owners too. Somebody who may see a document but not its tag sees that there is a private tag, and not its name.

## Regular work

| When | What |
| --- | --- |
| Each day, by a program | Ask `/healthz`, and look at the age and the result of the last backup. |
| Each week | Look at the tab **Needs attention** of the page **Tasks**, and at **State of the server** in the user menu. [System status](system-status.md) explains both and has the address for a monitoring program. |
| Each month | Look at the free space. The server takes no uploads with less than 512 MiB. Look at the [share links](share-links.md) without an end. |
| Twice a year | Restore a backup on another machine, and compare some documents. |

Depaper does the rest itself: it empties the [trash](trash.md#settings), [checks the files](file-check.md) each Sunday, [fetches mails](mail.md#when-the-mails-come) and [learns from the labels](automatic-matching.md#when-it-learns). [Regular jobs](settings.md#regular-jobs) has the times and how to change them.

## Update

There is no release yet, so an update is a build of a newer revision. **Make a backup first, and try the new version with a copy of the archive.** The first start of a new version can change the database, and the old version refuses it after that.

For a [Linux service](linux.md#update), run the script of the new package.

For Docker Compose, build the new image under a name of its own, so that the old one stays. Run this in the checkout of the repository. Replace `my-engine` with the Docker context of the installation:

```sh
context=my-engine
git pull --ff-only
revision=$(git rev-parse --short HEAD)
docker --context "$context" build --file image/Dockerfile --tag "depaper:$revision" .
```

Then name the image in the file `.env` of the installation, for example `DEPAPER_IMAGE=depaper:1a2b3c4d5`, and remove an older line with this name. Start it in the folder of the installation:

```sh
docker --context "$context" compose up -d --wait
docker --context "$context" compose logs --tail 30 webserver
```

Look at the number of documents, search for a word and download an original. **To go back,** stop the installation, [restore the backup](restore.md#restore-the-stopped-copy) from before the update, and set `DEPAPER_IMAGE` to the old name. The old image alone is not enough.

## Change the installation

| Task | Page |
| --- | --- |
| Change a setting of the server | [Settings by name](settings-index.md), [which value counts](settings.md#which-value-counts) |
| Move to another computer | [Restore on another Docker engine](restore.md) |
| Move from SQLite to PostgreSQL | [Move an archive](restore.md#move-from-sqlite-to-postgresql) |
| Connect to a database server with TLS and a client certificate | [Database](settings.md#database) |
| Give the files other names | [File names](file-names.md) |
| Fetch mails from Gmail or Outlook | [Connect Gmail or Outlook](mail.md#connect-gmail-or-outlook) |
| Do work that needs the server itself | [Commands](commands.md) |
| Move from paperless-ngx | [Migration](migration.md) |

If something does not work, go on with [Troubleshooting](troubleshooting.md).

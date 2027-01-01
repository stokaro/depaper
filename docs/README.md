# Depaper guide

Depaper is in development, and there is no published release yet. Use invented documents, or a [copy of an archive](migration.md).

| Part | What it has |
| --- | --- |
| [First steps](first-steps.md) | Start an empty archive, add a scan and find it again by a word on the page |
| [Daily use](daily-use.md) | Add, label, find, change, share and delete documents in the web interface |
| [Administration](administration.md) | Users and rights, regular work, updates and changes of an installation |
| [Settings](settings.md) | The settings of the server, also [by name](settings-index.md) with their defaults and values |
| [API](api.md) | Use the archive from a program, with examples and the [list of operations](api-operations.md) |
| [Migration](migration.md) | Move from paperless-ngx to Depaper, and back |
| [Troubleshooting](troubleshooting.md) | What to do when something does not work, with the messages that you see |
| [Questions and answers](questions.md) | Short answers, with links to the details |

## Daily use

| I want to… | Read |
| --- | --- |
| Add a document | [Upload a scan](first-steps.md#upload-and-find-the-page), [set up a scanner](imports.md#set-up-a-scanner) or [collect attachments from mail](mail.md) |
| Find something I read | [Search for words, dates and custom fields](search.md#query-language) or [save the filters for next time](saved-views.md) |
| Sort documents as they arrive | [Write a text rule](matching.md), [learn from past choices](automatic-matching.md) or [set up a workflow](workflows.md#set-up-a-workflow) |
| Send someone a copy | [Choose which file a visitor gets](share-links.md#which-file-a-visitor-gets) and [check when the link works](share-links.md#when-a-link-works) |
| Undo a deletion | [Restore a document from the trash](trash.md#in-the-web-interface) |
| Change my account | [Profile, password and second step](profile.md) |

## Administration

- Review [what protects the archive](security.md) and [who can read each kind of backup](security.md#which-copies-need-protection).
- [Install with Docker Compose](install.md), [build the image](image.md), [set up a reverse proxy](reverse-proxy.md) and [create the first administrator](settings.md#first-administrator).
- [Run Depaper on Linux without containers](linux.md), as one systemd service.
- Look up a [setting by name](settings-index.md). Check [which value counts](settings.md#which-value-counts) and [which names have no effect](settings-without-effect.md).
- Plan [file names](file-names.md), [regular jobs](settings.md#regular-jobs) and [trash retention](trash.md#settings).
- [Restore a stopped installation](restore.md) or [move from SQLite to PostgreSQL](restore.md#move-from-sqlite-to-postgresql). Check [what an export leaves out](export.md#what-is-not-in-it).
- Check [versions before a migration](migration.md#versions) and [verify the result](migration.md#check-the-archive). Review [API differences](migration-api.md) before reconnecting other programs.
- Use the [command line](commands.md) or try the [API examples](api.md). The [list of operations](api-operations.md) comes from the server.

## Coming from paperless-ngx

The [migration guide](migration.md) has the way to Depaper and back. If a bookmark starts with `docs.paperless-ngx.com/`, look up the rest of it in the [list of addresses](reference-addresses.md). It has the known sections and an entry for each setting, for example `configuration/#PAPERLESS_DATE_ORDER`.

## Work on Depaper

[How to contribute](../CONTRIBUTING.md) comes first. Then there are pages about the [API](api-resources.md), the [database](database-changes.md), the [comparison with paperless-ngx](comparison.md), [translations](translations.md), [accessibility](accessibility.md), [speed](list-speed.md) and the [instructions for coding agents](agent-skills.md). The decisions give reasons, for example for the [architecture of the server](decisions/server-architecture.md), the [web interface](decisions/web-stack.md), the [translations](decisions/translations.md) and the [version that Depaper follows](decisions/reference-updates.md).

Maintainers find the steps in [Publish a release](releasing.md) and [Check for copies](copy-check.md). The [list of releases](releases/README.md) has the notes of each one.

## Read the guide offline

Open the CI run for your build and download the **guide** artifact within seven days. Extract it into an empty folder. Open its `README.md` in a Markdown reader with table support. Check the commit against your build and follow **Open the guide**. Keep the folders together so the pictures and links between pages work offline. For source files, other project files and external sites you need a network connection.

The artifact **site** of the same run has the guide as HTML pages for a browser. A public site with the guide of each release is planned.

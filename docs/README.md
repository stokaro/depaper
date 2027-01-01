# Depaper guide

Start with [one scan in an empty archive](first-steps.md). To try an existing installation, make a backup first and follow the [migration guide](migration.md) on a copy. Depaper is in development. There is no published release yet.

## Read the guide offline

Open the CI run for your build and download the **guide** artifact within seven days. Extract it into an empty folder. Open its `README.md` in a Markdown reader with table support. Check the commit against your build and follow **Open the guide**. Keep the folders together so the pictures and links between pages work offline. For source files, other project files and external sites you need a network connection.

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

## Maintenance of Depaper

- [Publish a release](releasing.md) and [check for copies](copy-check.md) before it.

## Troubleshooting

| What happened? | What to check first |
| --- | --- |
| The sign-in page never opens | Check the port and [startup messages](settings.md#messages-at-the-start). If a check fails, fix the named setting before restarting. |
| I cannot sign in as the first administrator | The startup settings create an account only under [specific conditions](settings.md#first-administrator). Changing the initial password setting does not reset an existing password. |
| My upload failed | Look at [the result of the import](imports.md#where-the-result-is). Check the [file limits](imports.md#limits) and whether [the same file is already there](imports.md#the-same-file-again). |
| The scan opens, but search misses it | Check **Content** for the word. For missing text, check [recognition settings](settings.md#text-recognition). If the text is present, check [who can see the document](search.md#who-sees-what) and allow time for [indexing](search.md#how-the-index-follows-the-database). |
| A shared ZIP stopped working after migration | Check [the status of the bundle](share-links.md#after-the-takeover-of-an-old-installation). Review its documents before requesting a rebuild. A rebuild can change what visitors receive. |
| A scheduled workflow is off after a restore | Review [when it runs](workflows.md#run-a-workflow-on-a-schedule) and check the number of documents due before enabling it. An export can lack the history of earlier runs. |

For a problem across several documents, check [system status](system-status.md) and the [log page](logs.md#the-page). Keep document contents, access links and credentials out of support requests.

## Common questions

**Will I get back the file I sent?** Choose **Download**, then **Original file**. The [first scan](first-steps.md#restart-and-check-the-original) shows how to compare the bytes. A searchable PDF can be a separate file.

**Can I undo emptying the trash?** A document can be restored while it is in the trash. After permanent deletion you need a backup. Check [what gets removed](trash.md#what-goes-and-what-stays) before emptying it.

**Does every stored setting or workflow action work?** Some settings and actions are kept for migration. Check the [inactive settings](settings-without-effect.md) and [workflow actions](workflows.md#the-actions). For sign-in through an identity provider, see [OpenID Connect](settings.md#openid-connect-settings).

## Coming from paperless-ngx

If a bookmark starts with `docs.paperless-ngx.com/`, look up the rest of the address here.

| Address | In Depaper |
| --- | --- |
| `setup/` | [Container image](image.md) |
| `usage/#web-ui-upload` | [Upload a file](first-steps.md#upload-and-find-the-page) |
| `usage/#share-links` | [Share links](share-links.md) |
| `usage/#running-a-workflow-manually` | [Run a workflow by hand](workflows.md#run-a-workflow-by-hand) |
| `usage/#admin-status` | [System status](system-status.md) |
| `configuration/#PAPERLESS_DATE_ORDER` | [Import settings](settings.md#imports) |
| `configuration/#hosting-and-security` | [Access, sharing and backups](security.md) |
| `configuration/#PAPERLESS_WORKFLOW_SCHEDULED_TASK_CRON` | [Regular jobs](settings.md#regular-jobs) |
| `configuration/#PAPERLESS_DB_READ_CACHE_ENABLED` | [Settings without an effect](settings-without-effect.md) |
| `administration/#backup` | [Make a backup](export.md#make-a-backup) |
| `administration/#migrating-restoring` | [Restore an export](export.md#import-an-export) or [take over a copy of the database](migration.md) |
| `administration/#management-commands` | [Commands](commands.md) |

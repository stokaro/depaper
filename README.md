# Depaper

A self-hosted document archive, written in Rust. Depaper takes in scans, PDFs, office files and mail attachments, reads their text with OCR, and keeps them sorted, so that you can find any document later from a browser.

The functional target is [paperless-ngx](https://docs.paperless-ngx.com): the same features, a familiar interface and a compatible REST API, in an independent code base under the MIT License.

[Install with Docker Compose](docs/install.md) · [Try your first scan](docs/first-steps.md) · [User and administrator guide](docs/README.md) · [Troubleshooting](docs/README.md#troubleshooting)

**Status: early development.** The server starts, prepares its database, and has an API for users, groups, documents, tags, correspondents, document types, custom fields, [saved views](docs/saved-views.md), [workflows](docs/workflows.md) for imports and document changes, [settings](docs/settings.md#application-configuration) and the [status of the server](docs/system-status.md). It finds documents [by their words](docs/search.md). A deleted document goes to a [trash](docs/trash.md) first. Once a week, the server [checks all files](docs/file-check.md) for damage. You can sign in with a browser, also behind a [reverse proxy](docs/reverse-proxy.md). The [web interface](web/README.md) takes PDF files, pictures and texts, which Depaper reads and stores, see [imports](docs/imports.md). A scanner can put its files into a [folder of the server](docs/imports.md#the-consumption-folder). The web interface lists, filters and searches the documents, changes their fields, their custom fields and who may see them, one by one or many at once, and shows and prints their files. New documents get their tags, correspondent, type and storage path by [rules for their text](docs/matching.md), or as [similar documents](docs/automatic-matching.md) have them. A template can give new files [names that people can read](docs/file-names.md). Tags, correspondents and document types have lists with dialogs to change, share and delete them. Custom fields have a list too, with a dialog that also changes the choices of a selection. The list can be kept as a [saved view](docs/saved-views.md), and all views have a page. Use a [share link](docs/share-links.md) to give someone without an account a single file or several files in one ZIP. The share links page lists the links and lets you end them. The trash has a page too, and each user has one for the own settings. An administrator creates users and groups on a page, and gives them rights in one table. Another page shows the work in the background, and why an import has failed. The [workflow editor](docs/workflows.md#set-up-a-workflow) shows which triggers and actions the server runs. Staff can read the [log files](docs/logs.md) on a page too. Most other pages only say that they are planned. A command writes [all documents and all data](docs/export.md) into a folder as a backup, and another [reads it back](docs/export.md#import-an-export) into an empty archive. There is no release yet. The [container image](docs/image.md) can be built and tried.

[docs/decisions](docs/decisions) explains how it is built.

## What it will do

- Import documents from a watched folder, a mailbox, a browser upload or an API call.
- Recognize the text of scanned pages, and keep the original file next to a searchable copy.
- Sort documents by tag, correspondent, document type, storage path and custom fields.
- Fill in those fields by rules, or by learning from the documents you have already sorted.
- Search the full text, narrow the results with filters, and save a search as a view.
- Run workflows when a document arrives or changes.
- Serve several users, with permissions per document and links for sharing outside the archive.

The first target is the server with its web interface. Desktop and mobile applications are planned for later, as clients of the same API.

## Compatibility

The [API guide](docs/api.md) includes tested requests and a [list of operations](docs/api-operations.md). For server configuration, start with the [index of active settings](docs/settings-index.md).

Depaper follows the external contracts of [paperless-ngx v3.6.3](docs/decisions/reference-updates.md), including the REST API, and the formats and names that other programs depend on. The aim is that existing clients and scripts work with Depaper, and that an existing archive can be moved to it.

The move goes in one direction. [Exports](docs/export.md) are for backups, and paperless-ngx cannot import an export of Depaper. The way back is the old database, which Depaper does not change, or a backup from before the switch. Both are without everything that was added in Depaper. [The decision about exports](docs/decisions/exports.md) has the reasons.

Everything behind those contracts is Depaper's own design.

## Independence from paperless-ngx

paperless-ngx is licensed under GPL-3.0 and Depaper under MIT, so Depaper must not be a derivative work of it. This rule applies to every change:

- No code, text or markup from paperless-ngx enters this repository. This includes interface strings, translations, documentation, templates, styles, icons and test data.
- A port is a copy too, so code translated from Python or TypeScript to Rust is not allowed, and neither is text with the words changed.
- Depaper may reproduce ideas, behavior and the general look and feel. API paths, field names and file formats may match exactly where interoperability needs it.

Nobody both reads the paperless-ngx source and writes Depaper code. One side studies the source and writes tasks that describe behavior in its own words. The other side implements them without opening the source. Everyone may use the published documentation, a running instance seen from outside, screenshots and issue descriptions. [AGENTS.md](AGENTS.md) has the details.

Material that breaks this rule is removed and written again by someone else, from a description of the behavior.

Depaper is an independent project. It is not affiliated with paperless-ngx or endorsed by its maintainers.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). If you have read the paperless-ngx source, please read its first section before you write code.

## License

[MIT](LICENSE)

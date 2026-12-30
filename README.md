# Depaper

A self-hosted document archive, written in Rust. Depaper takes in scans, PDFs, office files and mail attachments, reads their text with OCR, and keeps them sorted, so that you can find any document later from a browser.

The functional target is [paperless-ngx](https://docs.paperless-ngx.com): the same features, a familiar interface and a compatible REST API, in an independent code base under the MIT License.

[Install with Docker Compose](docs/install.md) · [Try your first scan](docs/first-steps.md) · [User and administrator guide](docs/README.md) · [Troubleshooting](docs/README.md#troubleshooting)

**Depaper is in development.** You can [build the container image](docs/image.md) and try it with sample files. There is no published release yet. Before moving an existing archive, [test the migration on a copy](docs/migration.md).

## What you can do today

- [Upload a file](docs/imports.md), [watch a scanner folder](docs/imports.md#the-consumption-folder) or [collect mail attachments](docs/mail.md). Depaper keeps the original and can create a searchable copy of a scan.
- [Search the text](docs/search.md), filter by tags, dates and custom fields, and keep the result as a [saved view](docs/saved-views.md).
- [Edit documents](docs/documents.md) in the browser, individually or in bulk. You can add versions, [edit a PDF](docs/documents.md#editing-a-pdf) and [restore a document from the trash](docs/trash.md).
- Sort new documents with [text rules](docs/matching.md) or [examples from the archive](docs/automatic-matching.md). [Workflows](docs/workflows.md) can run on import, after a change, on a schedule or on request.
- Give users and groups access to individual documents. A [share link](docs/share-links.md) gives a visitor access to one file or a ZIP without an account.

For administration, start with [server settings](docs/settings.md#application-configuration), [reverse proxy setup](docs/reverse-proxy.md) and [file names](docs/file-names.md). Check [system status](docs/system-status.md), [logs](docs/logs.md) and [file integrity](docs/file-check.md) when an import fails.

The server and the [web interface](web/README.md) come first. Desktop and mobile clients are planned for later. They will use the same HTTP API. The [design decisions](docs/decisions) explain how the server works.

## Back up the archive

An [export](docs/export.md) saves documents and records for an [empty archive](docs/export.md#import-an-export). It [leaves out](docs/export.md#what-is-not-in-it) API tokens, task history and server settings. Save the settings and secret key separately. To keep tokens and pending tasks, [back up the stopped installation](docs/restore.md#save-the-stopped-installation).

Use a new empty directory for each folder export. Keep the last verified backup separate until you have [tested the restore](docs/restore.md). Protect every copy like the original archive. Even with a passphrase, the documents and their text remain readable.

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

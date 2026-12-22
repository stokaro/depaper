# Depaper

A self-hosted document archive, written in Rust. Depaper takes in scans, PDFs, office files and mail attachments, reads their text with OCR, and keeps them sorted, so that you can find any document later from a browser.

The functional target is [paperless-ngx](https://docs.paperless-ngx.com): the same features, a familiar interface and a compatible REST API, in an independent code base under the MIT License.

**Status: planning.** There is no code yet.

## What it will do

- Import documents from a watched folder, a mailbox, a browser upload or an API call.
- Recognize the text of scanned pages, and keep the original file next to a searchable copy.
- Sort documents by tag, correspondent, document type, storage path and custom fields.
- Fill in those fields by rules, or by learning from the documents you have already sorted.
- Search the full text, narrow the results with filters, and save a search as a view.
- Run workflows when a document arrives or changes.
- Serve several users, with permissions per document and links for sharing outside the archive.

## Compatibility

Depaper follows the external contracts of paperless-ngx: the REST API, and the formats and names that other programs depend on. The aim is that existing clients and scripts work with Depaper, and that an existing archive can be moved to it.

Everything behind those contracts is Depaper's own design.

## Independence from paperless-ngx

paperless-ngx is licensed under GPL-3.0 and Depaper under MIT, so Depaper must not be a derivative work of it. This rule applies to every change:

- **Nothing is copied.** No code, text or markup from paperless-ngx enters this repository. This includes interface strings, translations, documentation, templates, styles, icons and test data.
- **A port is a copy.** Code translated from Python or TypeScript to Rust, or text with the words changed, is not allowed either.
- **Ideas and contracts are free to use.** Depaper may reproduce behavior, concepts and the general look and feel. API paths, field names and file formats may match exactly where interoperability needs it.

Material that breaks this rule is removed and written again from a description of the behavior.

Depaper is an independent project. It is not affiliated with paperless-ngx or endorsed by its maintainers.

## License

[MIT](LICENSE)

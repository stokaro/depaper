# Exports and the way back to paperless-ngx

Issue: [#145](https://github.com/stokaro/depaper/issues/145). Date: 2026-12-24.

Approval: the owner decided this on 2026-12-24. An unchanged paperless-ngx v3.6.3 does not have to import an export of Depaper. The issue recommended option A.

A folder export has a [list of its files](../export.md#the-list-of-the-files) with their checksums, because `-d` deletes only what an earlier export has written ([#989](https://github.com/stokaro/depaper/issues/989)). Depaper exports to a folder or a ZIP file and imports both. See [export.md](../export.md). Writing ZIP files with Zstandard compression ([#534](https://github.com/stokaro/depaper/issues/534)) is planned.

## Decision

**An export of Depaper cannot go back to paperless-ngx.** This is option C of the issue. Depaper makes no promise for this route and does not test it.

The other direction stays a goal: Depaper imports the exports of paperless-ngx v3.6.3 completely.

| Option | Result | Reason |
| --- | --- | --- |
| A: every export can go back | rejected | The importer of v3.6.3 refuses a whole export because of one field or one type that it does not know. So Depaper could never add one to `manifest.json`, and could encrypt only the four secrets that v3.6.3 encrypts. |
| B: an option of the command writes an export that can go back | rejected | It is a second writer that somebody has to maintain, and its tests need a running reference. |
| C: no export can go back | chosen | One format, which can grow with Depaper. |

## The way back

Depaper does not write to the database of paperless-ngx, see [takeover.md](takeover.md#the-way-back). So these ways back stay:

- the old database, with the state of the moment of the takeover
- a backup from before the switch

Both are without everything that was added or changed in Depaper. A user can always download the files of the documents and import them again somewhere else.

## What follows

- **#143, the format.** The exports of Depaper have the same kind of files and records as those of v3.6.3, so one reader is enough, and scripts that read `manifest.json` find what they know. They can have more types, fields and keys, and can leave out what only v3.6.3 needs. `metadata.json` says that Depaper wrote the export, and names the version of the format. The documentation lists each type and field that differs.
- **#213, secrets.** Depaper reads the four protected fields of v3.6.3 exports. With a passphrase the writer uses [format 3](../export.md#the-format) to protect stored secrets in Depaper exports.
- **#144, the import.** It reads the exports of v3.6.3 and those of Depaper, and tells them apart by `metadata.json`.
- **Passwords.** New ones have a form that v3.6.3 does not know, see [passwords.md](passwords.md).
- **The documentation for administrators** says that an export cannot go back, in the [README](../../README.md#compatibility), later in the migration guide ([#74](https://github.com/stokaro/depaper/issues/74)) and in the help of the command (#142).

## What this makes harder

- A user who wants to return after months of work with Depaper has to import the new documents into paperless-ngx again, and to set their tags and other values there.
- The importer of v3.6.3 is no test for the completeness of our exports. The test is a full circle in Depaper: import an export of v3.6.3, export it, and compare the two. This is in #144.

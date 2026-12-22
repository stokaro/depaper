---
name: depaper-document-safety
description: "Protect stored documents, users' data and the server when changing import, storage, OCR and file processing, deletion, export, permissions, downloads or share links in Depaper. Use for behavior and reviews in these areas; prose and visual styling do not need it."
---

# Never lose a document, never show it to the wrong person

People throw the paper away after a scan. Treat every stored original as the only copy.

1. **Keep the original.** Store its bytes unchanged, with a checksum. OCR, conversion and page edits produce new files. Deletion is explicit and, where the contract has a trash, reversible.
2. **Commit the import before consuming the source.** Remove a file from the watched folder, or mark a mail as handled, only after the stored copy and the database record are durable. A failed import keeps its source and is visible to the user. Report a duplicate, never drop it silently.
3. **Treat files and database as two systems.** For each operation, define the order of the writes and what a crash between them leaves. Recovery must be possible without guessing. A rename caused by a metadata change must never overwrite another document's file.
4. **Distrust every input.** File names, types, PDFs, images, archives and mail come from strangers. Detect the type from the content. Limit size, page count, pixels, time and memory by the work actually done, not by declared values. A name or a path template must not leave the storage root, on case-insensitive and Unicode-normalizing file systems too.
5. **Contain external programs.** Pass arguments without a shell and handle names that look like options. Give each run a private temporary directory, a time limit and no more access than it needs. End its child processes on cancellation. Its output is input, so rule 4 applies.
6. **Check access everywhere.** Lists, search results, counts, suggestions, thumbnails, downloads, exports and background jobs all follow the same permissions. The default is no access. A share link is unguessable, can expire and can be revoked. Test each path with a second user who has no permission.
7. **Serve uploads as data.** An uploaded file must not run as active content in the application's origin. Set the type, the disposition and the content policy deliberately. Escape document text wherever it is shown.
8. **Keep secrets and content out of logs.** That covers tokens, mail passwords, document text and file contents, in errors as well.

## Tests

Interrupt the operation between its steps and compare the checksums of the originals. Cover damaged, encrypted, huge and misnamed files, name collisions, a full disk, a stopped external program and cancellation.

Use only synthetic or freely redistributable documents. Never commit a real letter, invoice or scan, not even a redacted one.

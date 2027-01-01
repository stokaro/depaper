# Read and change documents

Many parts of the server read or change documents: the API, the import, workflows, bulk actions, the search index and the exports. They all use the functions in `crates/core/src/document`, so that one rule has one place. This page says which function to use, and what the function does without being asked.

## Read

| You need | Use |
| --- | --- |
| Documents of a list, the newest first, with pages | `Archive::list::<Document>` |
| One document | `Archive::get_details::<Document>` |
| Only the IDs or a condition in a query of your own | `reader.visible(Kind::Document)` |
| Documents that a client names for one operation, or what they have in common | `DocumentSelection`, `Archive::count_selection` |
| The document that a file belongs to | `Archive::document_of_file` |
| The files of a document on the disk, for a client | `Archive::stored_version` |
| The technical details of these files | `Imports::file_facts` |
| Labels and dates that a user could fill in | `Imports::suggestions`, see [Suggestions](#suggestions) |

`DocumentDetails` says how much to read. The text of a document is large, so a reader names the part that it needs, and the default is no text. The same type has the version whose text and pages the caller wants.

Lists, search results and the trash use `Text::Page` when the caller asks for
complete texts. The query divides 8 MiB among the files it found, with at most
128 KiB per file. A larger text leaves its file ID in `deferred_text`.
`Archive::page_text` checks the account and access again before reading that
file. The server releases the connection before sending the text and escapes
at most 64 KiB at a time for JSON. The client still gets one page with the
complete `content` of each result. A search can highlight a word anywhere
in the text, subject to the usual time limit.

After the response starts, a lost permission or a read error ends the stream.
Discard an incomplete reply and request the page again. To skip the text,
choose fields such as `fields=id,title`. To get only the first 550 characters,
use `truncate_content=true`.

A document names other objects. What the reader learns about them follows #32:

- The IDs of a hidden tag, correspondent, type or storage path are there. The names are not. So `correspondent_name` is empty for a hidden correspondent, also in a file name.
- The path in the media folder can have the names of labels and of the owner in it. So a reader who cannot see one of these names never gets the path, see [Files](#files).
- Notes need the permission to view notes. The name of an author needs the permission to view users, or it is the reader.
- A copy of the same file is in `duplicates` only if the reader can see it. A copy in the trash is there only for somebody who finds it in their own trash, and not for everybody with whom its owner had shared it. The filter `has_duplicates` follows the same rule. The API shows copies only in the answer to `GET` of one document.

A count of documents, such as `document_count` of a tag, uses `reader.visible(Kind::Document)`. It never counts documents that the reader cannot see, or that are in the trash. A document with several versions counts once.

### Choosing a file

Open **File versions** on the document page. The newest file comes first.
Use the name, date and first eight characters of the checksum to tell the
files apart. The check mark shows which file is open. The page marks an
earlier file and remembers it while the document stays open.

The preview, text, file data, download and print controls all use that
file. **Share links** makes a [link to the file](share-links.md#which-file-a-visitor-gets)
you chose. To use an action that requires the latest file, select the
first entry in the menu. If somebody removes the selected file, the
page returns to the newest one unless you have text to recover.

Before you switch files, the page asks whether to discard unsaved text.
Your changes to the title, tags and other document fields stay.
**Rename version** saves the name separately. Leave the name empty to
remove it. If you have permission to change and delete the document,
**Delete version** moves the selected file to the trash after you confirm.
The original file always stays with the document.

### Editing a PDF

Choose a file in **File versions**, then choose **Edit PDF pages**. Save or
discard changes to the form first. This action needs the right to change
documents and ownership of the document. An administrator can also edit
it. A document without an owner is open to anyone who can change it.

The editor shows the original PDF of that version. Select pages to turn
or remove them together. Drag a page or use its up and down buttons.
**Split after page** starts a new part after that page. Page numbers
always refer to the original. **Reset pages** restores the starting order
and all the pages.

Choose **Next** to review the result. A new document for each part is
the default. Check whether to copy the fields and access rights. If you
choose to move the source to the trash, all its versions go with it,
and only after every part arrives. That choice needs permission to
delete documents. Without a split you can also make a new version.
People who can read the document can then read the result, including
through a public link that follows the latest file.

For a protected file, enter its password in the built-in preview.
If you use the PDF viewer of your browser, switch it off in Settings
first. Choose **Remove PDF password** to review who can read the new
copy. This action defaults to a new version. Only **Confirm** sends
the password to Depaper. The original stays protected.

**Confirm** starts the work on the server. You can close the window
and continue working. Follow the import in the upload panel. If the
server cannot confirm the request, check the tasks and the document
before trying again.

### Adding a version

Choose **Upload a version** in **File versions**. Choose a file and
optionally give this version a name. The menu shows the transfer and
the import. You can visit another page of the archive while they run.
Keep the browser tab open until the server has the file. The import
panel shows the document number so that you can tell two uploads with
the same file name apart.

If the connection drops, **Send it again** uses the same upload key.
If someone combined this document into another one while you were
waiting, the page cannot add your file to that other document. Check
who can read it before starting a new upload. See [the two upload
addresses](imports.md#a-new-version-of-a-document).

When the import succeeds, the new file appears unless you chose
another file in the meantime or still have a text correction to finish.
Without the right to see tasks, the panel can only confirm that the
server accepted the upload. The document shows the new version when
it next receives the updated list of files.

### Combining documents as versions

To keep the document on screen, open **File versions** and choose
**Add another document**. Find the other document by title and check
its number. You can give the added file a name.

To start from the list, select documents individually. In **Actions**
(**Change** on narrow screens), choose **Combine as versions**. Choose which document to keep. Its
files come first. Drag the other files into order or move them with
the arrow buttons. The last file becomes the current version.

You need permission to change and delete documents. You must own
each document or it must have no owner. An administrator with full
access can also combine documents. Finish any edits and uploads
first. Only the document you keep can already have several versions.

**You cannot undo a merge.** The other documents disappear from the
list. Their titles and tags do not transfer. Readers of the remaining
document can see all the added files and notes. Public share links
still serve the files their creators chose. See the [rules for file
operations](#changes-of-the-pages) for the other effects.

### When a new file arrives during a correction

The Content tab keeps a correction with the file you were reading. If
another file arrives, the page tells you that the text belongs to the
earlier file. Save writes to that file even after a reload or a lost
reply. The title, tags and other shared fields apply to the whole
document.

If that file is no longer available, copy your edits before closing the
document. A draft from an older client can also lack the file ID. In
that case the page lets you copy the entries but cannot save them.

### When access changes while a document is open

The web page checks the document every 30 seconds while the tab is active. If the server returns 404, the document may have gone to the trash or the reader may have lost access. The page stays open and announces both possibilities. The reader can copy unsaved text, including a draft note, or move to another document. Saving, printing and downloading stop until the server confirms access again. A network failure alone does not mean access changed.

The built-in PDF viewer keeps the visible pages and stops requesting more data. If the reader chose the browser's own PDF viewer, Depaper closes that frame because only the browser controls its requests. After access returns, the page loads the preview again and offers the actions the reader can use.

[See the warning on a desktop and a phone](../screenshots/document-access/README.md).

### When the file changes

The download menu and **File data** ask for the version on the screen. A newer upload can be waiting for the next refresh. When that version appears, its file data replace the old values.

An archive PDF can change without a new version. On each successful document refresh, the viewer checks the [file mark](#files) with a `HEAD` request. A new mark reloads the file. The built-in viewer stays on the same page, or the last one if the file is shorter. Changing the title alone leaves the pages in place.

See [Whole page at desktop and phone sizes](../screenshots/whole-page/README.md).

### Filters

`document/filter.rs` has the filters and says what they do. `crates/http/src/resources/documents/filters.rs` gives them the names of the contract. A filter follows three rules:

- The name of a hidden object is no value. `with_name_of` finds nothing with it, and an order puts the document behind the ones with a value. The IDs are not secret, because the document shows them.
- A filter tells nothing else about a hidden object either. `is_in_inbox` counts only inbox tags that the reader can see. paperless-ngx v3.6.3 also finds documents with a hidden inbox tag. Together with the IDs of the document, this tells the reader that the hidden tag is an inbox tag.
- A document without a value comes last, in both directions. The databases have different defaults.
- Days are the days of the time zone in the settings, also on the days when the clock changes.

`custom_fields__icontains` looks for a part of a decimal number in the text that the database makes from it. The systems write very small and very large numbers in different ways, so the result depends on the system: 0.0000001 is `1e-07` with PostgreSQL, `0.0000001` with MariaDB, and `1.0e-07` with SQLite. This is a known difference, and other numbers have the same text everywhere.

The list ignores an unknown filter and an unknown order, because old clients send some that nobody knows anymore. It refuses a value that it cannot read, with the name of the filter. A text can have 1000 characters, and `search` 20 words. Spaces around a text do not count. Use `more_like_id` to [find similar documents](search.md#similar-documents). This search always ranks the best matches first.

A filter that has to read something first is a `Filter::reading`. It gets the reader and the connection, and returns a condition. `Filter::ids` lets a list of documents through. Both work together with all other filters, the orders, the pages, `all` and the counts, and cannot show a hidden document.

`custom_field_query` finds documents by the values of their custom fields, see [below](#queries-for-custom-fields).

The [search](search.md) is not a filter, because it can wait for the index and has a warning, scores and passages in its result. `Archive::search` returns a `SearchResult`. Its `filter(order)` is for selections and counts of a list in this order, and `Archive::list_found` makes a page of a list from it.

With 100,000 documents, 5,000 tags and 400,000 tags on documents, most filters answer in less than 0.4 seconds on the three systems, and all in about one second at most. Only the filters that look into the texts take longer, see [database-tables.md](database-tables.md): 0.4 to 1 second with SQLite and PostgreSQL, and 1 to 4 seconds with MariaDB. A search with 20 words is in these numbers too, because it reads each text once. A machine with other work can need several times as long. We found no filter that a new index makes faster.

### Slow requests

A database goes on with a statement when the client is gone, and the statement keeps its connection. Without limits, a few slow searches would take all connections, and nobody else could work. So each list and each count of a selection runs in `Archive::read`:

- The database itself ends a statement after 30 seconds. The answer is 503 then.
- Requests with a slow filter use at most a third of the connections. One more waits up to 5 seconds, and then it gets 503 with `Retry-After`. A request keeps its place until its last statement has ended, also when the client is gone.

`Filter::slow` marks a slow filter. Use it for each filter that reads the texts, or that needs more than a second in a large archive. More than ten filters together count as slow too, and so does a page of more than 1000 documents. Code that reads many rows for a client uses `Archive::read`, and not a connection of its own.

### A selection

`DocumentSelection` has the documents for one operation: a list of IDs, or everything that passes some filters. Use it for each operation on several documents. It never contains a document in the trash. With a search in the filters, `SelectionRequest` asks the index first, and refuses the request if the index is not complete.

- In a list of IDs, an unknown document is a wrong value. A hidden one gets the same answer, so nobody learns that it exists. Nothing happens then.
- With filters, the operation can change many documents. So `read_strictly` in `crates/http/src/api/filters.rs` refuses everything that the list ignores: an unknown filter, an empty value, a part of a list that is not a number. A spelling mistake would select documents that the user does not mean. For the same reason, `all` without the field `filters` is an error, and an empty object finds all documents.
- With a search in the filters, a client also sends the `ordering` of its list in `filters`. With a [threshold](search.md#typing-errors), a list in the order of the scores leaves out weak documents, and a list with another order shows them. Without `ordering`, the selection is the one of the first list, so an operation on a list by date would miss some documents. v3.6.3 leaves them out in both cases.

### The numbers of many lists

`POST /api/documents/counts/` counts the documents of up to 50 lists with one request. Only Depaper has this path. The sidebar shows a number at each saved view, and the server does not know which filters a view stands for: only the client turns its rules into parameters.

```http
POST /api/documents/counts/

{"filters": [{"tags__id__all": "3"}, {"query": "gas NOT water", "ordering": "-created"}]}
```

Each entry has the form of `filters` in a selection. The answer has one number for each, in the same order: `{"counts": [8, null]}`.

- **`null` means that the server did not count.** A filter is wrong, the index is not complete, or the time was over. The other lists have their numbers all the same.
- **The server counts for 5 seconds at most,** one list after the other. So one request never has more than one connection. The database itself ends a count when the time is over. The lists without a search come first, and the ones with a slow filter last.
- If the time was over, a client can ask again for the lists without a number. As long as each answer has some new numbers, the server has only not reached the others. A list that gets no number alone is too slow, and a client should not ask for it often.

### Files

`Archive::stored_version` checks the rights and says which file a client gets: the newest version, the one that the client names, or the version whose ID is in the path. The files of an entry in the trash are there for everybody who sees the entry, which is its owner and not a user with a grant.

For the download, the preview and the thumbnail, everything that sends a stored file makes its answer with `StoredFile` in `crates/http/src/api/file.rs`. Do not write these headers a second time:

- The content comes from a stranger. All types except PDF get a policy that puts the file into a sandbox, so a stored page or SVG picture runs no script and belongs to no origin. A stored script or style sheet is sent as plain text, because a page of the interface could load it. Browsers show PDF files in a protected viewer, which does not work in a sandbox.
- The name has two forms, `filename` in ASCII and `filename*` with the exact name. The name of a hidden correspondent is not in it. With `follow_formatting`, the name is the path in the media folder, but only for readers who may see this path. All others get the usual name.
- A path can have the labels and the title of an earlier time: a new name of a label does not move files, and a [failed move](file-names.md#if-a-file-cannot-move) leaves the old name. So only the owner of the document and superusers see one, see `StoredVersion::has_hidden_name`. A document without an owner shows it to superusers only. The owner does not see it either while the document has a label whose name is hidden from them. Nobody sees a path that v3.6.3 has written after a way back, or one that is left after a failed move. While files are on their way, only superusers see the path.
- The server opens the file once and takes the size, the time and the content from it. If a new file takes its place, the client still gets the old one completely. If the file gets shorter, the connection breaks. The server keeps 128 KiB of a file in the memory for each request.
- A client can ask for one part of a file with `Range`. The reference always sends the whole file.
- `ETag` has the checksum of the database, the size and the time of the open file, and the name for the client. So a thumbnail gets a new tag when it is made again, and a preview when the title changes. The preview and the thumbnail send `Cache-Control: no-cache`: the browser keeps the file and asks each time. A download has no tag.
- `Depaper-File-Mark` is the same without the name for the client, and a download has it too. It tells a client that loads a file in parts whether all of them belong to the same file, see the [additions](api-resources.md#additions-of-depaper).
- A missing file is 404, and a name that leads out of its folder is 500. Only the log has the name of the file, together with the ID of the document.

### Send documents by mail

`POST /api/documents/email/` sends documents as attachments of one mail. An administrator sets up the [mail server](settings.md#mail) for all users, and `email_enabled` in `/api/ui_settings/` says whether there is one.

| Field | Meaning |
| --- | --- |
| `documents` | The IDs, at least one and 100 at most |
| `addresses` | The mail addresses, with commas between them, 50 at most. All of them get the same mail and see each other. |
| `subject` | Not empty. Line breaks become spaces. |
| `message` | Not empty. It leaves as plain text, exactly as it is. |
| `use_archive_version` | `true` by default. Then each document sends its archive file, or its original if it has none. With `false`, it is always the original. |

- The user needs the right to view documents, and must see each of them. If one is hidden, the answer is 403, and nothing leaves. An unknown document gives 400.
- It is always the newest version. The attachment has the name of the [download](#files). If two have the same name, the next ones get `_01`, `_02` and so on.
- The sender is `PAPERLESS_EMAIL_FROM` for everybody, and not the user. So an answer goes there too.
- The answer 200 comes when the mail server has taken the mail. That can take some time with large files. If the server refuses the mail, if there is none, or if a file is missing, the answer is 500, and the log has the reason. Nothing is sent then.
- All files of one mail can have up to 100 MiB together. Most mail servers take much less.
- **Whoever can see a document can send it, to any address.** There is no right of its own for it: the same user can download the document and send it in another way. The [history](#history) of each document says who has sent it, when, and to which addresses.
- **One user can send to 200 recipients in an hour, in all such mails together.** After that, the answer is 429, and `Retry-After` has the seconds until this mail can leave. So somebody with a stolen account cannot send masses of mails, and the provider does not block the address of the installation. An address counts again in each mail. A request with a mistake does not count.
- Each send attempt logs the user ID and the numbers of documents and recipients. This entry omits addresses, the subject and the message. A separate delivery error can name a recipient or include the mail server's reply.
- The mail server of the installation sees each document that leaves this way.

`POST /api/documents/{id}/email/` does the same for one document, without the field `documents`. It exists for old clients.

### The files of many documents

`POST /api/documents/bulk_download/` sends the newest files of a [selection](#a-selection) as one ZIP file. `crates/http/src/resources/documents/bulk_download.rs` makes it with `ZipWriter` of ArcForge.

- **The server finishes the ZIP file before it sends a byte.** It needs room for the whole file in `PAPERLESS_SCRATCH_DIR`. The open file has no name. Closing the response releases its space, even if the client leaves early.
- **The server checks access to the whole selection twice**, before packing and again before sending. A hidden document gives 403. If a version or its name changes during packing, the server refuses the download with 409. The second check uses the IDs from the first check, even for a request with filters.
- **The response includes the size of the file.** A client can tell if the transfer stops early. If the server cannot write the archive, the client gets an error instead of a partial file.
- **A file that the server cannot open** does not end the download. `missing-files.txt` in the ZIP file has the ID of its document and its name, in the language of the user. If no file at all is there, the answer is 404. An empty selection gives an empty ZIP file. The report always has the name `missing-files.txt`. A document or folder with that name gets a number even if the report is empty.
- Each name is there once. The next file with the same name gets `_01` before its extension. Names that differ only in their case count as the same, because Windows and macOS would write one file over the other.
- `follow_formatting` takes the paths in the media folder, under the same rules as for a single file. A reader who may not see the path gets the usual name.
- **Each name works on Windows too.** The characters `\ : * ? " < > |` become `-`. A run of periods becomes one period. A part never ends with a period or a space. Otherwise `Expand-Archive` there unpacks no file at all because of one name. A path that ZIP does not allow, for example with more than 64 folders in each other, becomes `document-15.pdf`.
- **The browser saves the file.** The interface submits a form with a [CSRF token](api-resources.md#what-you-get-for-free) in a field. This keeps the ZIP file out of the memory of the page.
- A user can have four downloads at once. The server allows 32 across all users. Further requests get 429 for the user limit and 503 for the server limit.

`compression` defaults to `none`. Use `deflated` for a smaller file that most programs can open. Some programs cannot read `bzip2` or `lzma`, so only the API offers these methods.

### Versions

A document can have several files, for example a scan and later a better scan. Each one is a version. `POST /api/documents/{id}/update_version/` adds one, `PATCH /api/documents/{id}/versions/{version_id}/` changes its label, and `DELETE` at the same address moves it to the [trash](trash.md). The API calls the first file the root version. It has the number of the document, stays as long as the document, and is never replaced.

The newest version is the one that everybody gets. If it is deleted, the version before it takes its place, and if it comes back from the trash, it is the newest one again. These are the parts of a document and where they come from:

| From the newest version | From the first file | From the document, for all versions |
| --- | --- | --- |
| `content`, and with it the search and its passages | `original_file_name` | title, date, owner and rights |
| `page_count` | `mime_type` | tags, correspondent, type, storage path |
| download, preview and thumbnail | `archived_file_name` | archive serial number |
| everything in `metadata/`, also its `original_mime_type` and `original_filename` | the filters `mime_type`, `original_filename` and `checksum` | custom fields and notes |

The first two columns are the ones of v3.6.3, so a client can see `mime_type` `application/pdf` for a document whose download is a picture. Take the type from the answer of the download, or from `metadata/`. A client gets one certain version with `?version=<id>`, or with the number of the version in place of the one of the document.

The search finds a document by the text of its newest version, as in v3.6.3.

Each version has a number inside of its document, `version_index` in the API. The first file has 0. `last_version_number` in `depaper_documents` keeps the highest one that was ever given. It never gets smaller, so a new version does not get the number of a deleted one, also when that one is gone for good. All actions for versions lock the row of the document first, so two of them never take the same number.

A new version goes through the same [import](imports.md#a-new-version-of-a-document) as a new document.

### Technical details

`GET /api/documents/{id}/metadata/` says what is stored: checksums, sizes, types, paths, barcodes, the language of the text and the properties inside of a PDF or an office file. `document/facts.rs` reads what the database knows, and `resources/documents/metadata.rs` looks at the files.

- **A missing file** has no size and no properties, and the rest of the answer is there. After a takeover, the file of somebody else at this place counts as missing too.
- **Paths** are below the folder of the originals or of the archive files, and never start at the root of the server. Only the owner and superusers see them, by the rule in [Files](#files). For everybody else they are empty. v3.6.3 shows them to everybody who can see the document.
- **Properties** come from the XMP metadata of a PDF. A stranger wrote the file, so a child process with limits reads them, for 5 seconds at most for both files of a version. Each user gets one version at a time, and the places for this work are not those of the imports and the thumbnails. So a user with slow files waits alone. Metadata with more than 1 MB, more than 500 attributes in one element, more than 500 names of namespaces, or more than 200,000 elements and texts are not read. The XML reader compares attributes and names with each other, so a small file could take all of the time. A file whose properties cannot be read has an empty list, and for a PDF the log has the reason. All other types have an empty list. Properties with a namespace that nobody knows are in the list too, while v3.6.3 leaves them out. For an office file, the same process reads the title, the author, the times, the counts of pages and words, and other entries. Their keys are the names of Tika, for example `dc:title` and `dcterms:created`, as clients know them from v3.6.3. `namespace` and `prefix` are empty, and what Tika says about its own work is not there. RTF files have an empty list until [#296](https://github.com/stokaro/depaper/issues/296).
- **The language** comes from the first 5000 characters of the text, with the library [whatlang](https://github.com/greyblake/whatlang-rs) (MIT). It guesses short texts badly. So a text with less than 60 letters needs a guess of which the library is sure, and a text with less than 25 letters gets no guess. Then the first language of `PAPERLESS_OCR_LANGUAGE` counts, if it uses these letters, and otherwise `en`.
- **The copy of a client** stays valid until something of the answer changes. `ETag` has the values of the database, the sizes and times of the files, and the version of Depaper. So an answer with 304 does not read the files.

## Change

`Archive::open::<Document>` finds the document and checks the rights. `Opened::change` writes a `DocumentInput`. A field with `None` keeps its value. Code that changes documents inside of its own transaction calls `change_document`, for example for a bulk action.

In one transaction, the function

1. locks the row of the document, reads it again and repeats all checks,
2. writes the fields, the text, the tags and the grants,
3. writes the entries of the history, see below,
4. leaves a mark for the search index, see below.

The input is a difference and never a complete document. So two people who change different fields at the same time both keep their change.

### Many documents at once

`POST /api/documents/bulk_edit/` changes many documents: the correspondent, the type, the storage path, the tags, the custom fields, or the owner and the grants. `Archive::start_bulk_edit` checks the request and adds a task, and the answer has the number of the task. The queue does the work later. `document/bulk_task.rs` has the task, and `document/bulk.rs` the change.

- **All or nothing.** The change, its entries in the history, the messages and the end of the task are one transaction. If the server dies during the work, nothing has changed, and the task gets the status `failure`. It does not start again by itself.
- **The documents are the ones of the request.** A filter runs when the request arrives, and the task has the IDs. A document that passes the filter later does not change, and one that does not pass it anymore changes all the same.
- **The rights count twice**: at the request, where the answer is 403, and when the work starts. If the user has lost a right in the meantime, or if a document is in the trash, the task fails and its text names the documents.
- **The queue does one task after the other.** So a change waits until the imports before it are done, as in v3.6.3.
- **No failure lasts, except that the database is away.** A task that tries the same thing again and again would stop the queue of everybody. `persist` in `crates/core/src/persistence.rs` has the rules, also for the [import](imports.md). After a conflict with another change, a task runs again up to 50 times, and an import up to 200. If the connection ends during the work, it runs up to 5 times while the database answers others, and 20 times at most. A change that is larger than the limit of MariaDB ends at once, with this reason. `Error::meaning` in `depaper-database` says which of these an error is. It names every variant, so whoever adds one has to decide.
- **The user hears of the end** through the [live connection](live-connection.md#bulk_operation_status). Nobody else does.

`change_all` has one statement for all documents wherever it can, because everybody else waits with SQLite. In a measurement with 10,000 documents, a release build and one processor, SQLite needed less than 0.3 seconds for each kind of change, and all other changes wait during this time. MariaDB needed about one second, and PostgreSQL up to four on a busy computer. There, only changes of the same documents and of documents that they link to wait.

**One request has a limit**, and `too_large` in `document/bulk.rs` checks it before anything makes the new values. A small request can stand for millions of rows: 3,000 documents that link to the same 3,000 have 18 million ends of links. So a change can write 100,000 rows for tags, fields, grants and links. Each link has two, and the tags above a tag do not count. Its texts can have 32 MiB in all documents together, because the database has each text three times: the value, its form for the search, and the history. The answer is 400, and says what counts, what the limit is, and to select fewer documents. At the limit, with a release build and one processor, SQLite needed up to 3.0 seconds, MariaDB up to 1.9 and PostgreSQL up to 5.6. One document that gets very many links takes longer: with 30,000 links on a busy computer, SQLite needed 5.0 seconds, MariaDB 18.5 and PostgreSQL 25.6.

One simple thing has no limit, because a person who does it for the whole archive has no smaller request. These work for any number of documents: a correspondent, a type, a storage path or an owner, up to three tags with all tags above them, a field with a value of up to 1024 bytes or with one link, and one user or group in the grants. In an archive with 200,000 documents and SQLite, each of these for all documents took between 2.3 and 5.6 seconds, and all other changes waited up to 4 seconds. On a busy computer, they waited 5 to 13 seconds for 100,000 documents. MariaDB needed 9 to 18 seconds for the 200,000 and PostgreSQL 15 to 73, also on a busy computer, but other changes waited 0.2 seconds at most.

`change_all` reads and writes the values of 100 documents at once, and the entries of the history go to the database in parts of one megabyte. So the memory does not grow with the size of a value times the number of documents. `crates/core/tests/bulk_memory.rs` has a limit for it.

A change writes many rows in parts, and PostgreSQL would plan the statements of the later parts for the small table of the first ones. The same change took 4 seconds or almost two minutes then. `expect_growing_tables` turns this off for the transaction.

`change_all` ends with one call of `touch` for all documents that really changed. Whatever has to follow from a change of any document belongs there.

`POST /api/documents/delete/` moves many documents to the [trash](trash.md) in the same way: a task does it, and it moves all or none. The user needs the right to delete each of them.

### Reading a document again

`POST /api/documents/reprocess/` reads documents again, for example after a change of the settings for OCR. The answer has the number of a task, and this task only adds one more for each document. So a document that nobody can read does not end the others, and a client sees the end of each one. The commands [`document_archiver` and `document_thumbnails`](commands.md) do the same work without a task.

After the request task succeeds, use its `task_id` as `parent_task_id` on `GET /api/tasks/`. Each reading names this request in `input_data.parent_task_id`. Filter by `status` for the number of pending, started, successful, failed or revoked readings. The same request filter works on `GET /api/tasks/status_counts/`. It counts only the current attempt per document. A previous attempt remains in the history and names its replacement in `result_data.next_task_id`. Access to tasks still applies. Readings made before migration 26 have no request number.

- **What changes:** the newest version gets another text, another thumbnail and another archive file. The number of pages is the one of the new reading. If the settings want no archive file, the old one stays. The pages of a [mail](imports.md#mails) get the layout that the settings have now. **The original never changes**, and the title, the tags and the time of the last change stay too.
- **`remote_ocr` records a request.** With `true`, each task keeps that request
  when it waits or starts again. This selects eligible files in `workflow_only`
  mode. With `always`, the service reads every eligible file. Without
  [approval and complete settings](settings.md#external-ocr), the worker
  logs an explicit request and reads the document locally.
- **A text that somebody has corrected is lost to the reading, and not to the history.** The new text takes its place without a question, as in v3.6.3. The [history](#history) has an entry with the old and the new text, so nothing is gone for good. The entry has no user, because the task of a document belongs to nobody.
- **Reading takes long, and nobody waits for it.** Others can change, move and delete the document meanwhile. The engines read a private copy. When they are done, Depaper looks again under the lock of the media folder: the document is not in the trash, the version is still the newest one, its file is the one that was read, and nobody has corrected its text since the engines began. If not, the task fails, says why, and changes nothing. A correction that somebody makes while the document still waits for its turn is replaced.
- **A failure leaves everything as it was.** The text, the archive file and the thumbnail change in one step or not at all. If only the picture of the first page fails, the old thumbnail stays.
- **All other work goes first.** The queue starts a new reading only when nothing else waits. So an upload waits for the document that is being read at this moment, and not for the thousand behind it.
- **An interruption is repeated.** If the server ends during a reading, the task starts again, up to three times. An orderly stop does not count: the same task waits for the next start. Another end counts only if the attempt had its copy of the original. So if the media folder is on a share that hangs, you can stop and start Depaper as often as you want, and the document does not fail because of this. While the share hangs, the reading waits up to its [time limit](settings.md), and no import runs, because an import needs the media folder too. If the disk of the media folder is not mounted, each task fails with this reason and changes nothing, and a command ends. Start the operation again when the folder is back.

#### TIFF files with wrong pages

Before the change for [#439](https://github.com/stokaro/depaper/issues/439), Depaper showed some TIFF files with wrong pixels, for example a fax with a line that ended too early, or a picture with a palette of an old program. The original is right, and only the archive file, the thumbnail and the text can be wrong. A new reading makes all three again, so the text recognition runs again too, and a text that somebody corrected by hand is replaced, as described above.

- **All TIFF files:** `POST /api/documents/reprocess/` with `{"all": true, "filters": {"mime_type": "image/tiff"}}`
- **Look first:** `GET /api/documents/?mime_type=image/tiff` lists them, and `POST /api/documents/reprocess/` with `{"documents": [15, 27]}` reads some of them. The list in the interface has "Read again" for the selected documents.
- **Without the server:** `document_archiver --overwrite --document 15` reads one document. Without a number, it reads all documents of the archive, whatever their type is.

If a file is damaged, the task of the new reading says which pages have a part that is missing or can be wrong.

`crates/core/src/renewal` has the work. `storing.rs` puts the files into their places in this order:

1. A note in `depaper_unfinished_removals` says that the new files belong to nobody.
2. The files get their names. The new archive file gets a free one, because the old one still has the best name. The new thumbnail waits under a name beside the old one, because a thumbnail has only one fixed name.
3. One transaction writes the new text, the path of the archive file, the entry in the history and the end of the task. In the same transaction, the note changes: it has the old archive file and the new thumbnail now.
4. The new thumbnail replaces the old one by a rename, the database learns about it, and the old archive file goes.
5. The new archive file gets the name of the old one, as in every [move](file-names.md): a note, a second name for the file, the path in the database, and then the first name goes.

All of this happens under one lock of the media folder, so no other document with the same title can take the name. If the name is not free, for example because the old database still needs the file, the new file keeps its number, and a mark says that somebody has to look at the name later. When the file that had the name goes, the names are looked at again. A new title counts more than the old name: if the file has got another name since the reading, it keeps that one.

**The path and the checksum in the database always belong to the same file.** After step 3, the path leads to the new file under its number, and then to the same file under the old name. On a disk where a file cannot have two names, the note of the move leads to it for a moment. So a reader gets this:

- Whoever has opened the old archive file reads it to its end, also if it is deleted meanwhile. This counts for a download, and for the operations on pages, which look at the end whether it was still the right one.
- Whoever has asked the database before the reading and opens the file after it finds nothing at the path, or a file with another checksum. Then the server asks the database again and sends the new file.
- A viewer that loads a file in parts has the `ETag` of the old one. With the next part, it gets the whole new file.
- Whoever asks for the thumbnail between the rename and the next transaction gets the new one, because the note names it.

After an interruption, the next start does what the notes say. Before step 3, the new files go. After it, the rest of the steps 4 and 5 happens. If somebody kills a command beside a server, the server does the same within half a minute. If it cannot, for example because nobody may delete a file, it tries again after a minute, then after two, and at last once an hour. The log has the reason each time. A file that the command was just writing has a name such as `.depaper-tmp-…` and belongs to nobody. The next start of the server removes it. `apps/depaper/tests/renewals/kills.rs` kills a server at random moments and looks at every file. Some of the kills come just when the old archive file is gone. `the_name_comes_back_after_a_stop_in_each_step` in the same folder ends step 5 after each of its parts.

[Beside an old installation](trash.md#beside-an-old-installation), the files that the old database names stay until its data is gone.

### Older bulk operations

Versions 9 and 10 accept these methods at `POST /api/documents/bulk_edit/`. Put the options in `parameters`. The selection, the method and the trigger stay at the top level. The server logs the method and the path to use in new scripts. It logs no parameters.

| Method | Path for new scripts under `/api/documents/` | Selection |
| --- | --- | --- |
| `delete`, `reprocess`, `rotate` | `delete/`, `reprocess/`, `rotate/` | `documents` or `all` with `filters` |
| `merge`, `remove_password` | `merge/`, `remove_password/` | `documents` |
| `edit_pdf`, `split`, `delete_pages` | `edit_pdf/` | One ID in `documents` |

For example, this request makes two documents from the first four pages of document 15.

```http
POST /api/documents/bulk_edit/

{"documents":[15],"method":"split","parameters":{"pages":"1,2-4"}}
```

Each part copies the metadata and the grants. Its title ends in ` (split 1)`, ` (split 2)` and so on. With `delete_originals: true`, the source goes to the trash after all parts arrive. Otherwise it stays. A split needs the rights to add and change documents.

For `delete_pages`, give a list of page numbers starting at 1. For example, `"pages": [2, 4]` leaves pages 1 and 3 of a four-page file in a new version. A missing page fails the task without adding a version. An empty list changes nothing. Both methods read the latest version. To replace them with `edit_pdf/`, list the pages to keep, number each output with `doc` starting at 0, and set `update_document` for a new version.

### Changes of the pages

`rotate/`, `edit_pdf/`, `remove_password/` and `merge/` make new PDF files of stored ones, and `merge_as_versions/` makes one document of several without a new file. All five are below `/api/documents/`, take only JSON, and answer like `bulk_edit/`: with the number of a task. `crates/core/src/pages.rs` has the operations, and `crates/processing/src/pages.rs` the calls of qpdf.

The page editor uses `POST /api/documents/{id}/edit_pdf/` and
`POST /api/documents/{id}/remove_password/`. Both take one file ID
in `documents`, `source_mode: "explicit_selection"` and the latest
file ID in `current_version_id`, even when the user chose an older
file. The other fields are the same as on the corresponding paths
above. If the file has moved to another document or a new file has
arrived, Depaper returns 404 before it prepares a task. An older
server cannot accept these paths. Retrying on a path without the
document ID could change a different document.

- **A new file is complete, or there is none.** Depaper looks at the end of each file that qpdf has written, and at its number of pages, because qpdf does not always notice a full disk. The operation fails then, and all documents stay as they are. [The record about the engines](decisions/document-engines.md) has the reason.
- **No stored file changes.** The result is a new version or a new document. The operation reads the original and not the archive file, except for `merge/` with `archive_fallback`. If somebody deletes one of the versions meanwhile, also only into the trash, the operation fails and makes nothing.
- **The new files go through the import**, like an upload. One request can make 10,000 files at most, because they wait in the same queue as the uploads of everybody. The end of the operation means that all files are made and wait for their import. They come into the queue in one transaction, so either all of them wait or none. The limit for the waiting imports of one user counts at the request and again at this moment, because several operations can wait at the same time. Each import has its own task with the result.
- **The old document goes last.** With `delete_original` or `delete_originals`, the record of the operation has a list of its imports. Each import takes itself off the list in the transaction that stores its document. The last one moves the old documents to the trash in the same transaction. So at every moment, the old documents are in the archive or all new ones are. If an import fails for good, or if the user may not delete the documents anymore, the old ones stay. They stay also if one of them has another version than the one that the operation has seen, for example because somebody has uploaded one meanwhile. The new documents do not have these pages. `apps/depaper/tests/page_edits/kills.rs` kills the server at random moments and compares the bytes.
- **A single new document gets the archive serial number** of the old one. With several new documents, nobody can say which one has the page with the number. So the old document keeps it in the trash.
- **The password is nowhere.** `remove_password/` calls qpdf while the client waits for the answer, and gives it the password through the standard input. The task gets the open files, which wait in `depaper-imports` below the data folder until their import. If the task fails, for example because the server ended, or if it could not be stored, they go at once. Only a connection that breaks during the commit leaves them until the next start, because the task is perhaps there. So a server that starts again needs no password. A wrong password is a failed task.
- **The rights** are the ones of an owner. The user owns the documents, or nobody does and the user may change documents. A shared right to change is enough only for `merge/` and the older `split` method without `delete_originals`. New documents need the right to add documents, and `delete_original`, `delete_originals` and `merge_as_versions/` the right to delete them. The rights count at the request, when the work starts, and before the old documents go.
- **What is left out has a name.** The result of the task has `left_out` with the number and the reason of each document that was no PDF or had no password. A joined file has the attached files and the form fields of all documents, but the bookmarks of only one, because qpdf cannot join them. `without_bookmarks` names the others.
- **Old documents that stay have a name too.** Then the result of the last import has `originals_kept`, with the number and the reason of each one that the user can see: `other_version`, `no_right`, or `other_document` if only another document of the same operation has a reason.

A signature in the old file is not valid in the new one, because the bytes are others.

`merge_as_versions/` is one transaction without an import. The files of the other documents become versions of the root, in the order of the request, and the last one is the current version. The root keeps its values. It gets the first archive serial number of the others if it has none. Notes and share links move to the root. A link that was there before still leads to the same file, also one to the root itself, because nobody has shared the files of the others. The history of each document stays with its file: `/api/documents/{id}/history/` shows it as before. Links between documents that lead to the others go away. The numbers of the others are the numbers of versions from then on. There is no way back, so the operation needs the right to delete. A document that has versions already cannot become one.

### Failures in a batch

A page operation, a manual workflow or a run of form recognition can fail for some documents and finish for others. Each document that failed has an entry in `result_data.failed` on the task. For example, `[{"document_id":42,"reason":"damaged"}]` means that the server could not read the file of document 42. A completed run without individual failures has an empty list. A rejection of the whole request can have only the usual error message. The sender and superusers can see the failure list. The English `error_message` remains available to older clients.

| Reason | What to check |
| --- | --- |
| `damaged`, `file_missing` | Check the stored file. |
| `needs_password`, `wrong_password` | Check whether the file opens with a password. |
| `no_such_page`, `no_pages_left` | Check the page numbers and keep at least one page. |
| `workflow_failed`, `ocr_failed` | Check the workflow or form template and the server log. |
| `uncertain` | Check the document before trying again. The server could not confirm the change. |

Documents skipped by the operation stay in `left_out`. A live message about a failed page operation also gives the sender `page_failures` with up to 20 entries in `failed`, the remaining count in `more` and whether any files were made in `partial`. The user can receive that message without access to the task list.

Before a manual workflow or a batch of form recognition starts, Depaper checks whether the longest possible result fits in the MariaDB packet limit. If the server answers 413, send smaller batches. If the worker has a lower limit and the failure list does not fit, the result keeps its error message and sets `failed_list_omitted` to true. Check the documents before starting again.

### Rules for several documents

A change that touches more than one document locks all of them first, in the order of their IDs. Otherwise two such changes can wait for each other. The database stops one of them then, and `repeated` runs it again, so the result is still right but late.

A change of one document locks the document first and then the tags that it adds. A label that goes away, or a tag that moves, uses the same order: `label::hold_documents` locks the documents of the label before anything locks the label. Otherwise the two can wait for each other, and PostgreSQL notices that only after one second. A document can still get the label before its lock. So `label::lock_documents` finds and locks the documents once more after that, and nothing is missed. For such a document the order is wrong again. The database then stops one of the two changes, and `repeated` runs it again. The same can happen with an import of a document that has links to others, because it locks its tags first.

Custom fields come before documents: `custom_field::hold` locks the fields first, and then the documents together with the ones at the other end of their links, each in the order of their IDs. So a choice cannot go away before a document has it, and both ends of a link change together. A document can get another field or link while `hold` waits for it. Then `hold` locks the rest too, and a field comes after documents. Two such changes can wait for each other. The database stops one of them, and `repeated` runs it again, up to five times.

### Archive serial number

Only one document can have a number, and documents in the trash keep theirs. The error says that another document has the number. It says that this document is in the trash only if the user can see it. The same rule holds for each new message about another document.

`GET /api/documents/next_asn/` suggests a number: the highest one of all documents plus 1, or 1 in an empty archive. Documents that the user cannot see count too, as in v3.6.3, because their numbers are taken. So each user with the permission to view documents can learn the highest number of the archive, and nothing else. Depaper also counts the documents in the trash. v3.6.3 does not, and can suggest a number that it refuses then. Gaps are not filled. The number is only a suggestion: if somebody else saves it first, the change is refused with 400. The largest number is 4294967295. After it, the suggestion is one that no document can have, and the change is refused with the reason.

### Tags

- A document with a tag also has all tags above it. A new tag brings them along.
- A tag that goes away takes the tags below it along.
- A client sends the complete list. If the document has a tag that the client cannot see, and the list does not have it, the tag stays. The answer has it. The same is true for the tags above it.
- `remove_inbox_tags` removes all inbox tags, also hidden ones, except those that the same request adds.
- `remove_tags` removes the tags that it names, also hidden ones, see [Additions of Depaper](api-resources.md#additions-of-depaper).
- When a tag moves below another one, all documents with this tag get the new tags above it, also the ones in the trash.
- When somebody deletes a tag, the tags below it are deleted too. If one of them belongs to somebody else, nothing is deleted.

A client can send `expected_removed_tags` to limit which tags may disappear from documents. Suppose that you confirm the removal of Office (ID 5) and somebody then moves Furniture (ID 8) below it. A request to remove Office with `"expected_removed_tags": [5]` gets 409 if any selected document would lose Furniture. Even a change to the title in the same request is undone. The web interface reads the tags again so you can review the new names. A bulk change cannot remove a hidden tag that the page could not list.

If a bulk edit would remove a tag missing from the list, cancel the edit and keep its parent or ask an administrator to review the selection. When a private tag blocks automatic inbox removal on a single document, the editor retries the other changes on the same revision and tells you it skipped automatic removal. It still checks the tags you chose to remove.

For a bulk edit, put the list in `parameters`. The server checks before adding a task. If a tag moves after the task has been added, the task checks again before writing and reports the conflict in its result. Review the tags and start a new edit. The list never removes tags by itself. A tag that the same edit adds back needs no confirmation. Clients that omit the list keep the previous behavior.

These rules also hold when a tag and its documents change at the same moment. Two locks are the reason, and code that writes the tags of documents needs both:

- Whoever adds a tag to a document locks the tag and looks at its place again, with `hold_places` in `change.rs`. So the tag cannot move or disappear before the document has it.
- Whoever moves or deletes a tag locks all documents that have it, also after the lock of the tag. So a tag that a document has already needs no lock.

The [import](imports.md) creates a document without tags and then calls `change_document` in the same transaction, so these rules hold for new documents too. A new document also gets the inbox tags that its owner may see, and all of them if it has no owner. Only the rights for the single tag count. The global permission to view tags does not matter here, as in the reference.

A bulk action names the tags to remove and the tags to add. It removes first, so an added tag brings back a tag above it that the same action removes. For custom fields it is the other way: a field in both lists goes away. Both are as in v3.6.3.

### Custom fields

`custom_field.rs` has the definitions, and `document/custom_field.rs` the values.

- A client sends the complete list. A field that is missing goes away with its value. A field without a value (`null`) is not the same as a missing field.
- The type of the field decides which values are right. An unchanged value is always right, because an old installation can have values that break the rules. A client that sends back what it got must not fail.
- An error has the position in the list. `Problems::add_in_list` makes one.
- An infinite number of an old installation is `null` in the API. `null` from a client keeps it, because the client sends back what it got and cannot know that there is a value. Another number replaces it, and it goes away with the field.
- A link can have any length with every database. An amount without a currency can also have the forms `.5`, `5.` and `+5`, and spaces around it. The server keeps the text as it is.
- A value that changes writes an entry in the history for each field. A field that goes away has the value `None` there, like a field without a value.

### Queries for custom fields

In **Documents**, open **Custom fields** in the filters. On a phone, open **Filters** first. The menu is available to people who can see custom fields. For example, choose an amount field, **At least** and `10.00`. Choose **Add a condition**, a payment field, **Equals** and **Yes**. Set **Match** to **All conditions**. In a language that uses a decimal comma, type `10,00`.

The list follows the last complete query. Finish or remove an incomplete condition to apply the other changes. **Saved views** keeps the filter, including a date relative to the day the view opens. For example, **On or after**, **In the past**, `30` and **Days** include today and the 30 days before it. The server uses the time zone of the archive.

Use **Add a group** to combine different kinds of matches. **Not** is available for a single nested group. The menu lets you add up to five entries in a group and four levels. It also shows deeper saved queries, conditions from older lists of required fields and values that only the API can express. You can remove a condition for a deleted field.

`document/field_query.rs` reads the parameter `custom_field_query`, a query in JSON:

| Form | Meaning |
| --- | --- |
| `["Amount", "gt", 100]` | A condition: the name or the ID of the field, an operator, a value |
| `["AND", [query, ...]]`, `["OR", [query, ...]]` | All of them, or at least one |
| `["NOT", query]` | All other documents, also the ones without the field |

A query has at most 10 levels, 20 conditions and 1,000 values in all its lists together. For links, each list in `in` counts as a condition. The case matters in the names of fields and operators, and not in `AND`, `OR` and `NOT`.

| Operator | Types of fields | Value |
| --- | --- | --- |
| `exact`, `in` | all | One value, or a list of values |
| `exists` | all | `true` for the documents with the field, `false` for the others |
| `isnull` | all | `true` for a field without a value, `false` for one with a value |
| `icontains`, `istartswith`, `iendswith` | `string`, `longtext`, `url`, `monetary` | A text. Upper and lower case are the same. |
| `gt`, `gte`, `lt`, `lte`, `range` | `integer`, `float`, `date`, `monetary` | One value, or a list with the first and the last value |
| `contains` | `documentlink` | A list of IDs. The document links to all of them. |

- **An amount** counts with its number, whatever currency it has. The value can have a currency or not.
- **A choice** has its label or its ID as the value. An unknown one finds nothing.
- **A date** is a day such as `2026-12-31`, or relative to the day of the server: `today`, `yesterday`, `-1 week`, `in 30 days`, `1 month ago`. Only English words count. paperless-ngx v3.6.3 also knows other languages.
- **A part of a date** can be in front of the operator, for example `month__exact`: `year`, `iso_year`, `quarter`, `month`, `week`, `day`, `week_day` (1 is Sunday) and `iso_week_day` (1 is Monday). The weeks are the ones of ISO 8601.
- **`exact` and `in` for texts** compare the exact characters on every database. On MariaDB, they also find other cases and accents in v3.6.3, because the old columns compare that way.
- **`exact` for links** means these documents and no other one, in any order. In v3.6.3 the order matters.
- **The names of fields and choices are for users who may see custom fields.** Others can use the IDs, because the documents show them.
- **A problem has the position in the query as its key.** `{"custom_field_query": {"1": {"0": {"2": ["..."]}}}}` is about the value in the first condition of an `AND`.

`ordering=custom_field_<id>` sorts by the value: texts without upper and lower case, choices by their labels (by their IDs for a user who may not see custom fields), amounts by their number. The documents with a value come first in both directions, then the ones with an empty field, then the others. Links have no order. A list can have at most three custom fields in its order, and it waits for a place among the slow lists.

A field of the type `documentlink` has links to other documents, and each link has two ends:

- A new link needs the right to change the document at the other end. A hidden document is answered like an unknown one. A link that goes away needs no right for the other document.
- The other document gets the field if it does not have it. If the link goes away, it keeps the field, perhaps with an empty list.
- Both documents get a new `modified_at`, an entry in the history and a mark for the index. `OtherEnds` collects them, so a document that gets links from many others in a bulk action has one entry with the complete list.
- A document has no link to itself. An old installation can have one, and it stays until somebody removes it.
- A bulk action can give several documents the same list, and the list can have some of these documents. Such a document gets links to all the others, because each of them links to it.

A change of a field can change documents:

- The type cannot change while a document has a value, also a document in the trash.
- Settings that did not change are always right, like values. An old installation can have a choice with an empty ID, and it keeps this ID.
- A choice has an ID, and the documents have only the ID. A new label is no change of the documents, but the index has the labels.
- If a choice goes away, its documents keep the field without a value. If the field goes away, they lose it. Both write `modified_at`, the history and a mark for the index.
- A [saved view](saved-views.md#columns-with-custom-fields) loses the column of a deleted field, and orders by `created` if it used the field for its order. Its filters stay as they are.

### A related object is deleted

The documents stay and lose the correspondent, the type, the storage path or the tag. Each one gets an entry in the history and a mark for the index. `modified_at` does not change, as in the reference.

A workflow with the deleted object in a filter is turned off, because without this filter it would act on more documents than before. An action of a workflow loses the object and goes on. The log has a warning. The web interface does not say it yet.

## Suggestions

`GET /api/documents/{id}/suggestions/` says what a user could fill in: the labels whose [rules](matching.md) fit the current text, those that [similar documents](automatic-matching.md) have, and the first [dates on the paper](imports.md#the-date-on-the-paper). The server stores nothing and changes nothing. The page of a document shows them beside its fields.

- **All labels that fit are there,** and not only the first one. First come those with a rule, in the order of their names, and then the learned ones, the most probable one first. A label that the document has already can be there too, and a client hides it.
- **The first three dates of the text are there,** in the order of the calendar. If one of them comes twice, there are fewer. `PAPERLESS_NUMBER_OF_SUGGESTED_DATES` is another number, and with 0 there is none. The rules are the ones of the import: a day in the future or in `PAPERLESS_IGNORE_DATES` does not count, and with `PAPERLESS_FILENAME_DATE_ORDER` the name of the first file is read before the text.
- **The answer is for the asking user,** and not for the owner of the document. A label that this user may not see is never there. Without the permission to view tags, the list of tags is empty, and the same is true for the other kinds.
- **Only somebody who may change this document gets an answer.** Who may only look at it gets 403, and for a hidden document it is 404. The permission to change documents at all is not needed.
- **An old answer is never used again.** It can change with the text, with a rule, with the learned labels and with the rights of the user. So the `ETag` comes from the answer itself, and `If-Modified-Since` alone always gets a new answer.
- **A search needs a place.** Each user has one at a time, and four run at once on the server, because a slow regular expression can take seconds. Who waits for 20 seconds gets the answer that the server is busy.
- **Slow rules end after five seconds.** This is the time for all rules of one request together, by the clock. Then the answer has what was found until then, and the log says how many rules were left out. The learned labels and the dates are there in any case, and so are the rules for words. An import has more time, see [matching.md](matching.md#regular-expressions).

### Suggestions from a language model

After an administrator [approves a language service](settings.md#ai), choose
**Your filed documents**, **Language model** or **Both** above the title.
A dot marks a temporary choice that differs from your preference. **Look
for suggestions** uses the selected sources. With both sources selected,
each value appears once. If one fails, you can still use the other.
The editor waits up to five minutes for the language service. If you
change the saved text outside the inbox, ask again for the new version.

Check your preferences before opening an inbox document. By default the
editor requests suggestions for inbox documents as soon as you open them.
When the service is available, the default source is the language model.
This can send document text to the provider and incur a charge. Choose
**Your filed documents** to keep requests local or turn off automatic
suggestions to ask by hand.

Select a suggestion to fill in the form. Select the previous title to put
it back. **New names** opens a list of tags, correspondents and document
types you may create. Review each name before creating the entry. Creating
an entry saves that entry immediately. The document changes only when you
save the form. A new storage path also needs a template, so the editor
offers existing paths only.

`GET /api/documents/{id}/ai_suggestions/` requires permission to view
and change documents and to edit this one. It returns IDs for existing
labels, names for proposed labels, a title and dates. It never writes to
the document. The editor uses the current version. A model can be wrong,
so compare its proposals with the paper.

## Notes

`document/note.rs` writes and deletes notes. A new or a deleted note is a change of the document: it needs the right to change the document and the permission for notes, `modified_at` is new, the history has an entry, and the other pages and the search index follow. So whoever may change a document may also delete the notes of others. Nobody can change a note.

Each file of a document has its own notes under its own number, as in v3.6.3. The answer for a document has the notes of its first file, and those of another version are only at `documents/{version}/notes/`.

The API gives the text back as the client sent it, without the spaces and line breaks around it, also if the text looks like HTML. A client that shows it must not run anything in it.

## History

`history::record` writes an entry in the transaction of the change. So there is no change without an entry, and no entry for a refused change. `Change` knows who did it, from which address, and whether the history is on (`PAPERLESS_AUDIT_LOG_ENABLED`).

`changes` has the form of the API: a field with the old and the new value as texts, and tags as a list of names. The entry of a note has its number and not its text. A deleted correspondent or a moved tag writes an entry for each document too. The reference does not do that.

A [change of many documents](#many-documents-at-once) writes the same form as a change of one. A document that had the value already gets no entry. The reference writes lists with the IDs then, for each document of the request. Such entries from an old installation stay as they are.

### Who sees what

The owner of a document with the permission `view_logentry` and superusers read the history, and everybody with this permission if the document has no owner. A grant is not enough. An old entry can have names that the reader may not see now, so `history/shown.rs` removes them:

| What | Who sees it |
| --- | --- |
| Name of a tag | Whoever can see the tag now, with its present name. `hidden` is the number of the others. It says nothing more, so nobody learns whether a tag is private or deleted. |
| ID of a correspondent, a document type, a storage path or an owner | everybody who can read the history. A page finds the name if the reader may see the object. |
| Name and value of a custom field | whoever has the permission `view_customfield`. For the others both are empty. |
| Name of the user who made the change | whoever has the permission `view_user`, and this user. For the others it is empty. |
| Old paths of the files | superusers, because a path can have the names of labels that are private now |

This holds for the reader's own changes too, because a tag brings the tags above it along, also hidden ones. Superusers see everything as it was, with the old names.

For this, the entry of a tag also has its ID. The API does not show that there is one. Never look for a tag by the name in an entry: somebody could give a tag of their own this name, and see whether the guess is right.

### Entries without an object

A document that leaves the trash for good takes its entries along. The takeover can bring entries of other objects that are gone, and [`prune_audit_logs`](commands.md) deletes them.

A trashed document has no entry about the trash. Its row says when it was deleted.

## Search index

The search index is not in the transaction of the database. So each change writes a stamp for the document into `depaper_search_stamps`, in its own transaction, and the index follows. `search::update_later` does this for one or many documents. After a stop, the server finds the documents whose entry has another stamp. [search.md](search.md#how-the-index-follows-the-database) explains the rest.

Whoever changes something that the index has calls `search::update_later`: the fields of a document, its files, text, notes, values of custom fields and barcodes, and the labels of the choices of a custom field. The names of labels, users and custom fields are not in the index, so a new name needs nothing.

## Files on the disk

The name of a stored file can contain the title, the date, the correspondent, the type, the tags, the custom fields and the storage path. [file-names.md](file-names.md#when-files-get-new-names) says which changes move the files, and in which steps.

Whoever writes a function that changes one of these values calls `moves::mark` in the transaction of the change, and `Archive::follow_names` after the commit. The order for a change is: the database, the files, the workflows, the index, and the live message to the clients. Files come after the commit, because a transaction can be taken back and a move on the disk cannot. No transaction is open while files move, because it would hold up all other writers.

**A function with which a user changes documents also calls `workflow::run::start_later`** in the same transaction, so that the [workflows for changed documents](workflows.md#after-a-change) run. A change by a workflow must not call it, or two workflows could start each other for ever. So it is not a part of `touch`.

The path of a document can change between the moment when a function reads it and the moment when it opens the file. So everything that opens a stored file does it with `Archive::open_version`, which asks the database again and follows the note of a move. `MediaStore::open` alone is wrong for a stored document.

The move changes `modified_at` a second time, perhaps after the answer. A client that sends the time it has read as `unchanged_since` gets no conflict for this, because `depaper_documents` has the time before the move.

## Tests

`crates/core/tests/common/documents.rs` writes documents into the database without an import: `NewDocument` for a document with its first file, `NewFile` for one more version. The files do not exist on the disk. The tests of `depaper-core` and `depaper-http` use it. A test that needs files imports them, with the helper in `apps/depaper/tests/importer`.

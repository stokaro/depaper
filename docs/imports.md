# Imports

Every new document comes into the archive in the same way, whatever brings its file. The upload endpoint, the [consumption folder](#the-consumption-folder) and the [mails](mail.md#how-a-mail-comes-in) of an account use it. This page has the rules for users and administrators first, and then what a developer needs for a new source.

## What an import does

1. The source gives the file and what it knows about the document. The server checks both, writes a task and answers.
2. The queue takes the oldest eligible task. By default one worker handles imports in order. With [more workers](settings.md#imports), later imports can finish first. A [new reading of a document](documents.md#reading-a-document-again) comes after all imports.
3. The import calculates the checksum of the file, and looks for documents with the same one.
4. It finds the type from the content. The name of the file matters only for a PDF whose first bytes are damaged, and for a [text that looks like something else](#texts).
5. It reads the text, and makes the archive file and the thumbnail. [document-engines.md](decisions/document-engines.md) has the details.
6. The [rules](matching.md) of tags, correspondents, types and paths look at the text, and the document gets those that fit. Then it gets the labels that [similar documents](automatic-matching.md) have.
7. It stores the files in the media folder, under the name that a [template](file-names.md) gives, or under the number of the new document.
8. One transaction creates the document with its text, tags, fields, permissions and history and leaves the mark for the search index. This ends the task unless an [import script](#import-scripts) still has to run.
9. The import deletes the file at the source: the copy of an upload, or the file in the consumption folder.

A number of a document is never used twice, also when an import fails or when the document is deleted later. So there can be gaps.

If the first page cannot be drawn, for example because the PDF needs a password, the document gets a neutral picture as its thumbnail, and the import succeeds.

Some PDFs get only their text and no archive file, also with `PAPERLESS_ARCHIVE_FILE_GENERATION=always`. The log has a warning for each one:

- A signed PDF. Another file would not have the signature. The text of its pages is stored, and a signed scan is not read. Only the option `invalidate_digital_signatures` in `PAPERLESS_OCR_USER_ARGS` changes this.
- A PDF that needs a password. It has no text and no number of pages.
- A PDF that everybody can open, but that forbids printing or copying. Its text is stored, and a scan is read.

A damaged PDF is read as far as possible, and the original in the archive is always the file as it came. If something is lost, the task has a line for it in `missing`, in the language of the reader, and the upload panel shows it:

- **The file ends too early**, for example after a download or a scanner that stopped. A PDF has the list of its parts at its end, so Depaper sees it when this end is not there. If only a piece of this list is cut off, all pages are there, and there is no line. Two kinds of files get one in this case too. A file with changes that were saved later shows the state before them, and a protected one shows empty pages.
- **The file is damaged.** Bytes are missing in the middle: the list is not where the file says, or a part has another length than the file says. The same line comes if only PDFium can read the file.
- **The file names more pages than can be read**, with both numbers.

**Compare such a document with the paper, or with another copy of the file.** The original in the archive is damaged too.

Most repairs lose nothing, so they are only in the log. Many programs write small mistakes, and a line for each of them would teach people to ignore it. Of 2,694 [test files of veraPDF](decisions/document-engines.md), 344 need a repair, and none has a line. Nobody can see two kinds of damage: bytes that are wrong but not missing, for example a block of zeros in a picture, and a file with later changes that is cut in front of them. It looks like the file before the change.

The log says more about a damaged file:

- If the file had to be repaired, the log names the first damage, and each page that is empty after the repair, for example at the end of a file that was cut off. If the document keeps only its text and gets no archive file, Depaper looks for damage only if PDFium cannot read the file, or if a page is empty. So a page can lose a part of its text without a line in the log.
- If the file says a wrong number of pages, the document gets all pages that are there, and the log names both numbers. The same holds if the file names pages that it does not have. If the number is 0, below 0 or very large, the log has this line only if an archive file is made.

The recognition reads a tilted scan on a level copy. The page in the archive file becomes level too, but not with `PAPERLESS_OCR_DESKEW=false` and not with `PAPERLESS_OCR_MODE=redo`. This mode keeps the page as it lies in the scanner, because its other text would not be level after that. The words are at their places in all cases, but over a tilted page they stay level. A page that is turned gets level before Depaper compares the directions, so it can be turned and tilted. paperless-ngx v3.6.3 loses text with `redo`: on a page that is tilted by 3 degrees (`scan-tilted.pdf` of `crates/test-documents`) it finds 441 of 920 letters.

`PAPERLESS_OCR_CLEAN` removes small dots, dark borders and shadows at the edges of a scan before the recognition. A dark area stays if something light stands in it, because it can be a part of the page with words. With `clean-final`, the archive file shows the page without the dots and without the dark lid of the scanner: a border that is nearly black and runs along a whole side of the page. Shadows, photos and other dark parts of the page stay there. An empty black bar along a whole side looks like the lid, so it goes too, also if it is a redaction or the head of a letter. The option `--no-noisefilter` in `unpaper_args` of `PAPERLESS_OCR_USER_ARGS` keeps the dots, and `--no-blackfilter` keeps the borders and shadows.

A damaged picture is imported too, if a part of it can be read. The task has a line in `missing` that names the pages, for example "A part of page 2 is missing or can be wrong". **Compare such a page with the paper or with another copy**, because a number on it can be wrong. The log has more: how many rows are missing, and whether the file is cut or damaged. A picture with almost nothing left is refused. **No note does not prove that a JPEG is right:** the format has no checksum, so a single wrong byte can change the picture, and nothing shows it.

### Import scripts

Only a local administrator can [enable scripts](settings.md#import-scripts).
Each setting names one executable. Depaper starts it directly with no
arguments. Give an interpreted script a first line such as `#!/bin/sh`
and check that the interpreter is available. The program runs in a private
working directory. The import waits for it and the worker time limit
includes both scripts.

Both programs receive `TASK_ID`, the UUID of the import. New versions
and individual parts of a split scan have their own import tasks.

**Before processing.** After identifying the file, Depaper gives
`PAPERLESS_PRE_CONSUME_SCRIPT` two independent copies.

- `DOCUMENT_SOURCE_PATH` holds the input as it arrived.
- `DOCUMENT_WORKING_PATH` holds the file the script may change in place.
  Leave a nonempty regular file of the same format. Depaper checks the
  type, size and checksum before processing the result.

If the content changes, the edited file becomes the document original.
The supplied bytes remain separate. The sender or an administrator can
download them with `GET /api/tasks/{id}/original/` using the numeric task
ID and the right to read that task. Only an administrator can download
the input of a task with no owner. The backup includes these files.
If the script fails, no new document or version appears and the input
stays available for recovery.

**After saving.** Depaper commits the document and its files before
starting `PAPERLESS_POST_CONSUME_SCRIPT`. On a server with a search
index, the script waits for the index to catch up. If the index is
unavailable, the task reports a failure. The program can use the API
with its own authorization. If a workflow has already put the document
in the trash, the import succeeds and Depaper skips the second script.
It records the skip in the log and gives the script no files.

| Variable | Value |
| --- | --- |
| `DOCUMENT_ID` | ID of the new file or version |
| `DOCUMENT_FILE_NAME` | Download name with the date, correspondent if known, and title |
| `DOCUMENT_ORIGINAL_FILENAME` | Incoming name or `None` |
| `DOCUMENT_CREATED` | Document date, such as `2026-03-20` |
| `DOCUMENT_ADDED`, `DOCUMENT_MODIFIED` | UTC time, such as `2026-03-21 14:30:00.123456+00:00` |
| `DOCUMENT_CORRESPONDENT`, `DOCUMENT_TYPE` | Name or `None` |
| `DOCUMENT_OWNER` | Username or an empty string |
| `DOCUMENT_TAGS` | Names joined by commas or an empty string |
| `DOCUMENT_SOURCE_PATH` | Temporary copy of the saved original |
| `DOCUMENT_THUMBNAIL_PATH` | Temporary copy of the thumbnail |
| `DOCUMENT_ARCHIVE_PATH` | Temporary copy of the archive file or `None` |
| `DOCUMENT_DOWNLOAD_URL`, `DOCUMENT_THUMBNAIL_URL` | API paths ending in `/download/` and `/thumb/`, including the configured base path |

Use the paths only while the script runs. Depaper checks copies against
the stored checksums. Edits to those copies do not affect the document.
A nonzero exit code fails the task. The result includes `stored: true`
and the document ID. The document remains available and normal source
cleanup still applies. Check the external system before repeating an
action. A restart during the second script cannot tell whether it
already finished its work. Depaper records a failure instead of
automatically repeating the action.

The log records the exit code and up to 100 lines per stream by number,
at info level for standard output and warning level for standard error.
It omits the contents because a script can print the document. More than
64 KiB on either stream fails the script. Keep detailed diagnostics in
a private log controlled by the administrator.

### Office files

Depaper reads these office files itself. It needs no Tika, no Gotenberg and no LibreOffice, and `PAPERLESS_TIKA_ENABLED=false` refuses them.

| Files | State |
| --- | --- |
| Word: `docx` and `doc`. Rich Text: `rtf`. Excel: `xlsx`, and `xls` of Excel 97 to 2003. PowerPoint: `pptx`, `ppsx` and `ppt`. OpenDocument: texts `odt`, tables `ods`, presentations `odp` and drawings `odg` | imported |
| a file with a password, and a file from before Office 97 | refused with this reason |

- The text comes from the file. It has the notes, the comments with their authors, and the hidden slides and sheets too.
- A `docx`, `pptx`, `ppsx`, `xlsx` or `rtf` file can have another file inside it. Search also finds the outer document by words from an embedded office file, PDF or plain text file (`.txt`, `.text`, `.csv`). The name, when available, and the extra text follow the outer text. The PDF still has only the outer pages. A format Depaper cannot read has an entry in `missing`. External links are never followed.
- Everyone who can read the document can read this additional text, including hidden sheets. The same applies to services already authorized to receive document text. Previously imported documents keep their content until you process them again. The [conversion limits](decisions/office-files.md#text-from-embedded-files) cover all the files together.
- The pages show the sheets of a table with the size of paper and the area for printing that the file has. `####` stands for a number that is wider than its column, as in Excel. The text has the number.
- An `ods` file shows each cell with the text that the author saw. Some programs do not save this text. Then Depaper makes it from the value and its form, and the author can have seen it in another language or with more digits. A page without a value, a line or a drawing is left out, as LibreOffice does it.
- A part that somebody cut away from a picture in an Excel file is not on the pages. The original still has it.
- An `xls` file comes without its charts, without drawings in the formats WMF and EMF, and without colors that depend on the values of the cells. The words of the charts are in the text: their titles, and the names of their axes and series. `missing` has a line for each of these parts, and [#348](https://github.com/stokaro/depaper/issues/348) is about them.
- In an `rtf` file, a formula is one line of text, for example `1/(10)`, and a drawn shape with words is a plain box with these words. Slanted lines, arrows and other shapes without words are missing, and so are pictures in the formats of Windows 3 and of the old Macintosh. `missing` has a line for each of these kinds, and [#359](https://github.com/stokaro/depaper/issues/359) is about them.
- The archive file is a PDF with the pages, also with `PAPERLESS_ARCHIVE_FILE_GENERATION=never`, because a browser cannot show the original. `PAPERLESS_OCR_OUTPUT_TYPE` decides its format.
- The date of the document is the day of creation that the file has. A time without a time zone counts in the one of the server. A date before 1980 is no date.
- Fields and tables of contents stay as the author saved them. A date field in an `rtf` file that has no saved date has a line in `missing`.
- A date field on a slide shows the date that the author saw last, and not the day of the import.
- A drawing has one page in the PDF for each of its pages, also if they have different sizes. What the author hid, for example an object on a layer that nobody prints, is only in the text.
- Depaper does not calculate. A table shows the results that its file has. A formula without a result has an empty cell, for example in files that `openpyxl` wrote. Some programs, for example XlsxWriter and `xlwt`, write 0 or an empty text for each formula and leave the calculation to Excel. Both cases have a line in `missing`. Open such a file in Excel or LibreOffice, save it, and import it again.
- OCR never runs, so a text inside of a picture is not found.
- The pages have the fonts of the server. Calibri and Cambria, the usual fonts of Office, need the free fonts Carlito and Caladea, which have the same widths and are in the image. Without them the import works too, but lines and pages can end at other places. On Debian they are in the packages `fonts-crosextra-carlito` and `fonts-crosextra-caladea`.
- Tables, charts, gradients, shadows and arrows of a presentation or a drawing are pictures. They have 200 points for each inch, or 300 if they can have words in them, so they get unclear when somebody zooms in far. Text and plain shapes stay sharp, and a photo in the format JPEG stays the same photo. Only a photo that is cut, for example because it has round corners, or that something covers in part, is compressed again, with at most 300 points for each inch, so it can lose points. On a very large page it has fewer, because a page gets at most 16 million: about 100 for each inch on a poster in the format A0.
- What nobody sees of a photo on a slide is not in the archive file: a part that somebody cut away, the corners of a photo in another form, a part behind a shape or another photo, and the colors of a transparent part. About one point of the photo, and at most one of the page, stays at the edge of what covers it. The work to find these parts has a limit for each slide and for the whole file. A line by hand hardly ever reaches it, also if somebody goes over the same place hundreds of times. A form with thousands of lines that cross each other can, and then the import says that a covered part can still be in the file. A photo of the master or the layout keeps what is behind a shape, because it is a part of the template. **A box above words does not remove them.** The words are in the text, in the search and in the archive file, and the original has everything.
- No macro runs, and nothing is loaded that the file names, neither from the network nor from the server. A file with macros has a line about them in `missing`, but not a `doc` or a `ppt`, because Depaper does not look for macros in these two formats.
- The conversion of one file may take 5 minutes, or `PAPERLESS_WORKER_TIMEOUT` if that is shorter.

**What is missing.** Depaper compares the words in the parts of the file, in the text and on the pages. A word that stands beside or below the paper is not on the page. A file that loses a part of its content is still imported, because the original is there and a part of the text is better than none. The result of the task then has `missing`, a list of sentences in the language of the reader. The upload list of the web interface shows them too. The list has at most 50 words, pictures or letters of one kind, and the number of all. Nobody sees it who may not see the document. The log says the same without any word of the document.

A file fails if Depaper cannot read it, if its conversion needs more than 5 minutes or 1 GB of memory, and if most of its text is neither in the text nor on the pages. No setting changes these limits.

The conversion of a long file is the smaller part of its import. On one processor, a table with 2,000 pages needs 13 to 19 seconds for the pages, and 82 to 88 seconds for the archive file. More than half of the second time is the comparison of each page with the pages before, which every PDF gets. With one worker, other imports wait during this time.

### Mails

A mail is a file that begins with the header of a mail, for example with `From:` or `Received:`. With the ending `.eml`, the header can begin with any line, and it must have a `From:`. A file with the mails of a whole folder is refused. The document gets the words of the mail as its text, and a PDF with its pages.

- **The text** has the subject, the sender, the recipients, and the names and sizes of the attachments, then the words of the HTML and the plain text. The labels, for example `Subject:`, are always English, because workflows and searches can depend on them. This form was observed on a running paperless-ngx v3.6.3 ([#117](https://github.com/stokaro/depaper/issues/117)), and it must stay as it is.
- **The pages** are A4. The first part shows the header and the plain text, with links for the addresses in it. The second part shows the HTML of the mail with the pictures that came with it. A column beside several rows that is longer than a page moves these rows down, so that nothing of it is lost. `PAPERLESS_EMAIL_PARSE_DEFAULT_LAYOUT` [changes the parts and their order](settings.md#imports). A mail without HTML shows its text with each value.
- **The attachments** stay in the original. Depaper names them and does not open them. A part without a name has only its size, for example a picture in the text. Signatures, invitations without a name and other parts for programs are not in the list.
- **The date** is the day in the header, in the time zone of the server. A header without a time zone counts in the one of the server. If the header has no date that Depaper can read, it is the day of the import.
- **Depaper loads nothing from the internet.** A picture on a server is not on the pages, and the result of the task says how many there are. Many of these pictures only tell the sender that somebody reads the mail.
- **Depaper writes the HTML new** before it draws the pages. Only text, tables, lists, links, embedded pictures and simple styles get into the new one. There is no script, no form and no frame in it. Links lead only to `http`, `https` and `mailto` addresses.
- Words that a mail program hides are on the pages, for example the short text that some newsletters have for the list of mails.
- A mail inside a mail is an attachment. The words of its message are in the text and on the pages too, but not its subject, its sender and its date.
- If the mail names a character set that Depaper does not know, some letters can be wrong. `missing` then has the name.
- A mail without a sender fails. The limits are the ones for [office files](#office-files). `missing` says what the pages do not have.

The [details of the file](documents.md#technical-details) have each line of the header as it is in the mail. A line without a name, which some programs leave in the header, is under `x-line-without-name`, or a part of the subject if it stands behind it.

### Texts

A text can begin like the file of another program. A letter with the first line "C is the first letter" looks like Fortran, and one that begins with "MOVIE" like a film. So the name counts in this case: a file with the ending `.txt`, `.text`, `.asc` or `.log`, or without an ending, is a text if all of it is text. The source code `notes.py` is refused, and so is a picture with the name `letter.txt`.

Some formats are texts themselves, and no letter begins like them by chance. Depaper refuses them with every name, also with the ending `.txt`: HTML, XML, SVG, JSON, subtitles (SRT), vCard, iCalendar, PostScript, shortcuts to web pages (`.url`), and messages, keys and signatures of PGP. A mail and an RTF file count as what they are too. paperless-ngx v3.6.3 refuses the same files.

### Values

A value from the source wins over a value that the import finds itself.

| Value | Without one |
| --- | --- |
| Title | the name of the file without its extension. A title has at most 127 characters, and a longer one is cut. |
| Date | the day of creation in an [office file](#office-files), and the day in the header of a [mail](#mails). For other files the [date on the paper](#the-date-on-the-paper), or else the day of the last change of the file, in the time zone of the server. For an upload it is the day of the upload. |
| Owner | nobody, and then everybody with the permission to view documents sees it. An upload belongs to the user who sent it. |
| Tags | all inbox tags that the owner can see. They come in any case, together with the tags of the source and with the tags above them. |
| Correspondent, type, storage path, number, custom fields | empty |

The server checks the values when the source gives them, and refuses a wrong one at once. A tag or another object can be deleted while the file waits. The document is more important, so it comes without this value, and the log has a warning. If another document got the archive serial number in the meantime, the import fails and names the number. If the user is deleted, a superuser gets the task and the document.

### Barcode metadata

Enable [barcode storage](settings.md#barcodes) to read labels independently of OCR. The worker draws one page at a time and passes a private grayscale image to `ZXingReader`. The original stays unchanged. A page limit affects only which pages are scanned for labels.

Each file version keeps its own list in page order. Read `barcodes` in [document metadata](documents.md) to see each `page` (starting at 1), `value` and `format`. Search for `barcodes:ASN00123` or `barcodes.format:Code128` to find documents by their current version.

To add barcodes to existing documents, select them and run reprocessing. A complete reading replaces the previous list, including when it finds no codes. If the setting is off, the file type is outside the selection or the reader fails, the previous list stays. Check the log for reader errors. Rebuilding only the thumbnail leaves the list alone.

### Split a scan

Turn on [stack splitting](settings.md#barcodes) to file several letters from one PDF. A page with the exact code `PATCHT` separates them. By default that sheet is left out. With retention on it starts the next letter. Leading, trailing and consecutive separators never create empty documents. A page with a serial number or a tag that starts a part stays with that part.

For example, the parts of `letters.tiff` are `letters_document_0.pdf`, `letters_document_1.pdf` and so on. Turn on TIFF support first. Each part goes through its own import. It inherits the source, upload values, file time and mail rule. A path filter sees the original path. The pages beyond the reading limit stay in the last part. Each part stores only labels from its own pages, starting at page 1. Uploading a new version and reprocessing a document never split it.

Open **Tasks** to see how the whole scan ended. The parent succeeds only when at least one part was created and all parts succeeded. It has no document ID. A scan consisting only of separators or one with a failed part has a failed parent. Successful parts stay. Before trying again, check which ones were imported and correct any conflicting numbers.

Choose **Download original** on the parent task to recover the exact input, including a TIFF or the attachments of a PDF. This requires permission to view the task. Only the sender or a superuser can download it. For an input with no sender, ask an administrator. A workflow recipient does not get the original by receiving a part. The archive keeps a separate copy in `documents/depaper-scans` even after a successful split. Include it in backups and allow space for both the originals and the parts.

### Serial numbers and tags

A code starting with `ASN` supplies the archive serial number. The prefix is case sensitive. Depaper takes the digits after the first matching prefix. For instance, `ASN 30-1 a` gives 301. A number from the caller is checked first, then the one from the code. A value must be in the range 0 through 4294967295 and unused, including in the trash. A label with no digits clears the suggested number. A matching page begins a new part when splitting is on.

Tag rules apply to comma-separated values. For each value the first matching expression wins. Send `barcode_tag_mapping` as a JSON string containing an ordered object. The API rejects a nested object because its keys can change order. The default mapping `{"TAG:(.*)": "\\g<1>"}` turns `TAG:invoice` into `invoice`. An empty replacement uses the matched value. A tag can be created automatically. Choose this setting only for sources you trust. Without tag splitting, all parts receive the tags from the whole stack. With tag splitting, a matching page begins a part and only its tags go with it.

### OCR templates

For a form with a fixed layout, an OCR template says which parts of a page hold the title, date, archive serial number or values of custom fields. Depaper reads the archive PDF if there is one, otherwise the original PDF or picture. A text zone needs its languages in Tesseract. A barcode zone needs `ZXingReader`.

On import, Depaper tries the enabled templates whose text rules match. The document owner must be able to see the template. The template owner must be able to edit the document. An ownerless document can use any matching template whose owner may edit it. A template without an owner runs automatically only on documents without an owner.

The templates run in name order. The first value for each field wins. On a new document, values from the sender or from a rule at the start of the import take precedence. An empty custom field can still get a value. A number already in use, even in the trash, is skipped. Workflows for added documents see the result. A failure to read a form does not prevent the import.

Use the [template editor](ocr-templates.md) or the [API](api.md) to review a template before running it on stored documents.

- `GET /api/ocr_templates/document-page-image/{doc_id}/{page}/` returns the page, starting at 1. `POST /api/ocr_templates/test-zone/` with `document` and `zone` returns the text, the transformed value and the result of the pattern check. Neither request changes the document.
- `POST /api/documents/{id}/run-zone-ocr/` starts a task or reports that no template matches. All three requests accept `?version=` with the ID of a file version.
- `POST /api/documents/run_zone_ocr/` takes a document selection. Each document uses its newest version. A failed document makes the task fail, but the other documents can still get their values.

**A manual run can replace existing values.** An unreadable or empty zone never clears a field. Supply the ID of a visible template in `template` to use it even if it is disabled or its text rule does not match. Otherwise the automatic rules apply and the caller must also be able to see the template.

### The date on the paper

Among the first three usable dates, Depaper prefers a letter heading, such as a date after a place and comma, a date label or a date alone near the top. It gives less weight to dates of birth, orders and payments. Without a clue it takes the first date. The labels are available for English, French, German, Spanish, Italian, Portuguese, Dutch and Russian. A letter from last year gets the date of last year, also if it was scanned today.

A date counts if it is in the calendar, after the year 1900, not after today in the time zone of the server, and not in `PAPERLESS_IGNORE_DATES`. Depaper goes over all others and reads on.

| Form | Examples |
| --- | --- |
| Three numbers with `.`, `/` or `-` between them | `03.04.2021`, `3/4/21`, `2021-04-03` |
| A day, the name of a month and a year | `3 April 2021`, `3rd of April, 2021`, `03-Apr-21`, `5. März 2021` |
| The name of a month, a day and a year | `April 3, 2021` |
| The name of a month and a year. It stands for the first day. | `April 2021` |
| Chinese, Japanese and Korean dates | `2021年4月3日` |

- `PAPERLESS_DATE_ORDER` decides what `03/04/2021` is: 3 April with `DMY`, which is the default, and 4 March with `MDY`. If this gives no date, the day and the month change places, so `04/13/2021` is always 13 April. A year with four digits is always the year. If it stands first, the month comes next, except with `YDM`.
- The names of the months are known in more than 80 languages, in full and short, with and without accents. Depaper uses the languages of `PAPERLESS_DATE_PARSER_LANGUAGES`, or else the ones of `PAPERLESS_OCR_LANGUAGE`.
- A year with two digits is in this century up to `68`, and in the last one from `69` on. So a payment day such as `15.01.27` is in the future in 2026 and does not count.
- A date must stand alone. A digit directly before it, or a digit or letter directly behind it, makes something else of it, for example a number of an order. `20210403` is no date, and `10.12.10.11` is the address of a computer. A number behind another sign is no problem: `01.02.24-29.02.24` has two dates.
- A date stands on one line. Only the year behind the name of a month can be on the next one. The numbers have the digits 0 to 9, and not the ones of another script.
- With `PAPERLESS_FILENAME_DATE_ORDER`, for example `YMD`, a date in the name of the file wins over the text. Without this setting, nobody looks at the name.
- After 10 seconds, Depaper stops the search and takes the date of the file. The log has a warning then. A usual text of 10 MB needs less than a second.

A document that has its date from a mail or an office file is not searched, and a [new version](#a-new-version-of-a-document) never changes the date of its document.

### The same file again

Depaper compares the SHA-256 checksum with the originals and archive files of all documents and versions, also of those in the trash.

- By default, the file becomes a second document. Both list each other in `duplicate_documents`, and the log has a warning.
- With `PAPERLESS_CONSUMER_DELETE_DUPLICATES=true`, the import fails, the file is deleted, and the task names the document that has the file already. This is also right for uploads at the same moment: one of them becomes the document. The task does not show the number and the title of a document that its reader cannot see.

**With this setting, the only copy can be in the [trash](trash.md).** Then the new file is deleted, and the old one goes too when somebody empties the trash or after 30 days. The task names the deleted document only for people who can see it in their own trash. They see `duplicate_in_trash` set to `true`. A former recipient of a shared document sees only that a deleted document has the same file. Restoring it makes its name and number visible again to readers with access. Restore the document, or empty the trash and send the file again. If the document goes for good while the import runs, the file becomes a new document, and nothing is lost.

The same rule applies when only the matching version is in the trash. A new task records which file matched. Readers still see the number of the document. If someone later removes the file for good or moves it to another document, people with shared access stop seeing the duplicate in the task. Older tasks and tasks from a takeover can lack the file number. For these tasks, Depaper shows the duplicate only to people who can see the document even in the trash.

### A new version of a document

The web page uses `POST /api/documents/{id}/versions/add/`. This Depaper
endpoint requires the ID of the document itself. It takes the same fields
and returns the same task ID as `update_version/`. It returns 404 if the
document has become a version of another one. The client must not retry
that request through the other endpoint. The remaining document can have
different readers.

The existing `update_version/` endpoint also accepts a file ID. Both
endpoints check that the destination is still the same document after
the transfer. If the merge happens after the import enters the queue,
the task fails and keeps the file for recovery.

`POST /api/documents/{id}/update_version/` takes a file and a `version_label`, and answers with a task like the upload of a new document. The import is the same up to the last transaction. This one locks the document, gives the version the next number, and makes it the newest one. The older files stay where they are, and nobody writes to them. The name of the new file ends with `_v2`, `_v3` and so on. [documents.md](documents.md#versions) says which parts of the document change then.

- The user needs the permissions to add and to change documents, and the right to change this one. The server checks them before it takes the file, and again in the last transaction. If the document is in the trash then, or the user may not change it anymore, the task fails, and the file stays, see [the file after a failure](#the-file-after-a-failure).
- The values of the document stay, except for fields read by [OCR templates](#ocr-templates). A value from a new version replaces the old value on the main document. The inbox tags do not come back.
- A file that the archive has already follows the rules in [the same file again](#the-same-file-again). By default it becomes a version, also if an older version of the same document has the same content.
- Two files for the same document at the same moment both become versions. The one whose import ends last is the newest one.
- An [`Idempotency-Key`](#send-a-file-again) is for the file and its document together. The same key with the same file for another document is 422, because the version would be missing there.

### The name of the file

A client gives the name in the form as `filename="scan.pdf"`, or as `filename*=utf-8''B%C3%BCro.pdf` if it has other letters. Depaper reads the second form in UTF-8 and ISO-8859-1. If both are there, the second one counts, because it has the exact name. If it cannot be decoded, the first one counts, and without a first one the answer is 400. paperless-ngx v3.6.3 imports such a file with a replacement character in its name.

### Send a file again

A client that loses the connection during an upload does not know whether the server has the file. It can send the file again without a second document, when it gave the file a key the first time. [Make a request](api.md#make-a-request) explains `api` and `$server`:

```sh
key=$(openssl rand -hex 16)
api --header "Idempotency-Key: $key" --form document=@scan.pdf \
    "$server/api/documents/post_document/"
```

| The user sends | Answer |
| --- | --- |
| a new key | 200 with the number of the new task |
| a known key with the same file | 200 with the number of the task that is there already. Nothing is added, and the other values of the form do not count. |
| a known key with another file | 422, and nothing is added |
| an empty header, two of them, or more than 255 characters, or other characters than visible ASCII | 400 |
| no key | the file is added, as in paperless-ngx |

These rules hold also when both uploads arrive at the same moment, after the end of the import, and after a restart of the server. The details:

- A key is for one file, and it is random. Make a new one for a file that a person adds again on purpose, also after a failed import. The answer to the old key is always the old task.
- A key belongs to the user who sends it. The same key of another user is another key.
- The key is stored together with the task. A refused upload leaves nothing behind, so the same key can be used again. The key goes when somebody deletes the user or the task.
- The answer to a known key needs no space on the disk and no place in the queue. So it is not 429 or 507.
- When the server stops during an import, the task fails and another one does the work again. `next_task_id` in the `result_data` of the first one is the number of the next one. A client that follows a task goes on with this number. A known key leads to the newest task at once.

The web interface sends such a key with each file.

### Tell the size of the file

A client can lose bytes of a file before it sends them, and the form still looks complete. To be safe, it can send the size of the file in bytes as the field `file_size`:

```sh
api --form "file_size=$(wc -c < scan.pdf | tr -d ' ')" --form document=@scan.pdf \
    "$server/api/documents/post_document/"
```

If another number of bytes arrives, the answer is 400 with a reason for `file_size`. The server looks at the size before it looks at the key. So nothing is stored, a new key stays free, and a known key keeps its task. The client can send the same file with the same key again.

Without the field, only an empty file is refused. paperless-ngx ignores the field. The web interface sends it with each file.

### The rest of a refused upload

An error can be the answer before the file is complete, for example because it is too large. The server then reads the rest for up to 10 minutes and throws it away. Some clients look at the answer only after the last byte, and would report a lost connection otherwise.

## The consumption folder

Scanners, sync tools and scripts put files into one folder of the server, and Depaper makes a document of each one. When the document is stored, Depaper [deletes the file](#when-depaper-deletes-a-file). In the container, the folder is `/usr/src/paperless/consume`. [settings.md](settings.md#consumption-folder) has the settings.

A file becomes a document when all of this is true:

- Its name has the ending of a format that Depaper reads, in upper or lower case. All other files stay without a message. The import looks at the content, so a text with the name `x.pdf` becomes a text document.
- It is directly in the folder, or `PAPERLESS_CONSUMER_RECURSIVE` is on.
- Nothing hides it: a pattern or a folder name of the settings, or one of the names that systems and sync tools use for themselves. These are the files `.DS_Store`, `desktop.ini`, `Thumbs.db` and everything that begins with `._`, and the folders `.stfolder`, `.stversions`, `.localized`, `@eaDir`, `.Spotlight-V100`, `.Trashes` and `__MACOSX`.
- It is a regular file. Depaper follows no links there, because a link could lead to any file that the server can read. The log names each link once. The folder itself can be a link.
- It is not empty, and nobody has changed it for the time of `PAPERLESS_CONSUMER_STABILITY_DELAY`, 5 seconds by default. Each write starts this time again. This also holds for files that are there when the server starts.
- If it is a PDF file, a picture or a new office file, its end is there. [Without an end](#a-file-without-an-end), it waits until nobody has changed it for five minutes.

The document has no owner, so everybody with the permission to view documents sees it. Its task has the source `folder_consume`.

### Scan both sides in two passes

Set `PAPERLESS_CONSUMER_RECURSIVE=true` and `PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED=true`. Create a folder such as `Bills/double-sided` in the consumption folder. Give each scanner its own folder. Files in different folders never form a pair.

1. Scan the front pages into that folder as a PDF. For example, put pages 1, 3 and 5 in `a.pdf`. Wait for the task to say that the front pages are saved. They survive a server restart.
2. Within 30 minutes scan the backs in reverse order into the same folder. Pages 6, 4 and 2 in `b.pdf` give one document named `b-collated` with pages 1 through 6. If the last sheet has a blank back, scan only pages 4 and 2. Page 5 stays at the end.
3. Check the import task of the combined file. Depaper runs workflows and reads barcodes on this file. Folder tags and workflow paths leave out `double-sided`. With folder tags enabled, both `double-sided/Bills` and `Bills/double-sided` supply the tag `Bills`.

The [scanner settings](settings.md) let you change the folder name and allow TIFF input. The combined document is always a PDF. A file in another format stays in the folder.

Each saved input has its own task. A superuser can choose **Download original** on that task. The first task succeeds when the fronts are safe. If no backs arrive within 30 minutes, the task changes to a failure and appears again among the unacknowledged tasks. The original stays available. Start the next pair with the fronts.

Depaper checks for expired scans when it starts and every 30 seconds while it runs. The arrival time in the queue decides whether a pair is in time. A delay in processing the backs does not break up a pair.

If there are more backs than fronts, the second task fails and names both tasks. The wait also ends if the second file is unreadable, disappears or changes before Depaper can read it. Move any remaining files out of the consumption folder, check the page counts and start again with the front pages. A restart alone will not process the same rejected file again.

### Where the folder can be

The folder is only for new documents. Depaper deletes what it has imported, so it must never find its own files there. The server and `document_consumer` stop with a message when the folder

- is the media folder, the data folder, the scratch folder or the trash,
- is in `documents` of the media folder, or in the trash,
- is above one of these folders and `PAPERLESS_CONSUMER_RECURSIVE` is on. A name in `PAPERLESS_CONSUMER_IGNORE_DIRS` can keep Depaper out of them,
- is the media folder of another installation, or its `documents`. Depaper knows such a folder by its file `media.lock` or `.depaper-archive`.

A mount can hide all of this, also one that leads over the network back to the same disk. A link on the computer that shares the folder can do it too, and then it looks like a usual folder. So Depaper tests each folder before it takes the first file from there. It puts an empty file with a name like `.depaper-look-1f3a5c7e…` into the folder, looks for this name in all its own folders, and deletes the file again. If one of them has it too, the two are the same folder:

- At the start, the server ends and names both folders. `document_consumer` does the same.
- Later, for example because somebody mounts something else there, the log says it and Depaper takes nothing from this folder and from those below it. The server also goes on if the consumption folder was away at the start.

Each folder below the consumption folder gets its own test, and the empty file for a moment. A program that watches the same folders can see it. An import and a deletion ask first whether the folder of their file has passed the test. Depaper tests a folder again when something was mounted or unmounted, when another folder is at its place, and when the consumption folder was away.

Only the consumption folder waits for the test, and never the web interface. With 1,000 folders in the consumption folder and 1,000 below the media folder, all of them were done in less than two seconds. With 50,000 folders below the media folder, each test needed about half a second on a local disk, and 11 seconds on an SMB share of the same computer. A real network is slower. All new folders of one level share one test. If something is mounted or unmounted every second, as a host with many containers can do it, each import begins with a test.

If a server stops in the middle, or the connection to a share breaks, an empty file can stay. The next start deletes it.

The test needs the right to write, and room for one more file. If Depaper cannot create a file in a folder below the consumption folder that it has not tested yet, there is no test. Depaper imports the files there, and they stay. Without the right to write, they stay for good, see [when Depaper deletes a file](#when-depaper-deletes-a-file). If the disk is full, Depaper deletes them when there is room again. It tries the test again each time, so a right that somebody gives later has an effect at once. If Depaper can create the empty file and not delete it, it deletes nothing else there, and one empty file stays for each start of the server.

The test cannot see everything:

- A part of the media folder that is away at this moment, or whose mount shows new files late, for example one of rclone with a cache.
- A mount that joins several folders, for example with mergerfs.
- A folder that somebody replaces by a link on the computer that shares it, while Depaper runs, if the mount hides this: sshfs with `follow_symlinks`, and SMB with `noserverino`.
- A link on the computer that shares the folder, if it changes again and again between a usual folder and one of the archive while Depaper imports.

So do not join the consumption folder with a folder of Depaper, and do not lead a link from there to one. Before an import and a deletion, Depaper also looks whether a document has this content, and whether its stored file is in the same folder. So in the last three cases, only an original that somebody has changed by hand is in danger.

Depaper also leaves out each folder with the file `media.lock` or `.depaper-archive`, with everything below. The server writes `.depaper-archive` into `documents`, the folders there and `logo` at each start. The folders that a [template for file names](file-names.md) makes have none.

**Never mount a folder that a template has made in another archive.** Depaper cannot know it, because it has no file of Depaper and no document of this archive. It would import the originals and delete them there, and the other archive would lose its files.

### Set up a scanner

1. Give the scanner a user that may write to the folder and to nothing else, for example over SMB, FTP or SFTP.
2. The user of the server needs the right to read the files and to delete them. For the second one, it needs the right to write to the *folder*. In the container, this is the user 1000, or the one in `USERMAP_UID`. A start as root corrects the owners of files that are there already.
3. If the scanner makes long pauses between two pages, set `PAPERLESS_CONSUMER_STABILITY_DELAY` to more seconds than its longest pause. Depaper notices when a file [has no end yet](#a-file-without-an-end), and waits. But a scanner that adds the pages to a TIFF file one by one makes a whole file with each page. If its pause is longer than the delay, the first pages become a document, and what the scanner writes after that into the same open file is lost. A scanner that writes to a name like `scan.tmp` and renames the file at the end needs no longer time.
4. The scanner can use the same name each time. If it replaces a file that still waits for its import, only the new content becomes a document. A name with a number or with the time is safer.
5. To sort documents by folders, turn on `PAPERLESS_CONSUMER_RECURSIVE` and `PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS`. A file in `Bills/2024` gets the tags `Bills` and `2024`. A tag with this name is used in upper or lower case, first one without an owner. If there is none, Depaper creates one without an owner. The folders stay when they are empty. If a folder has a name that no tag can have, for example with more than 128 characters, the document comes without this tag, and the log says so.

### How Depaper finds the files

Linux tells Depaper about each change in the folder. Such a notification is only a hint: Depaper always looks at the folder itself, and it looks at everything every five minutes, so a lost notification costs time and not a file.

Some changes give no notification, because they happen on another computer. If the folder is on NFS, SMB or another network file system, or on a shared folder of Docker Desktop, Depaper sees this and looks at everything every 45 seconds. `PAPERLESS_CONSUMER_POLLING_INTERVAL` sets another time, and turns the notifications off. Depaper compares a file only with what it was at the last look, so the clock of the share does not matter.

An SMB share needs more care. Linux keeps the content of a folder there for 30 to 60 seconds, and each look in this time makes it longer. This matters for files that did not come through SMB, for example those that a program on the NAS itself, FTP or NFS has written. With 45 seconds, Depaper finds such a file at the second look at the latest, so after 90 seconds. With 30 seconds or less, it can miss the file for ever. If you want a shorter interval, mount the share with the option `nohandlecache`. Do not use the option `noserverino`: Linux invents the numbers of the files then. If the connection breaks while Depaper reads a file, and somebody replaces the file in this moment by one with the same size and the same time, the document can get parts of both.

Linux limits how many folders one user can watch. If there are more, the log names the limit, and Depaper looks every 45 seconds instead. `sysctl fs.inotify.max_user_watches` shows and changes the limit on the host.

If the folder disappears while the server runs, for example because a share is gone, the log says it once, and Depaper goes on when the folder is back.

A share can also hang, so that a program that reads there gets neither a byte nor an error. This stops nothing else:

- **An import that reads from the share** waits for 60 seconds. If no block of 128 KB comes in this time, its task goes back into the queue and waits. A share that is only slow goes on, up to the time limit of the import.
- **The other files from this folder** wait in the queue as well. This is no failure, so the list of tasks shows them as `pending`. Uploads and files from other folders go on. Until Depaper counts the share as away, an upload can wait for it, at most for a minute. If the errors of the share need more than 60 seconds to come, this can happen again at each new try.
- **When the share answers again,** the imports begin again by themselves, in their old order.
- **The watcher** waits for the share, and the files that are imported stay until then.

The log says once that the folder does not answer, with the file that Depaper read there last, and it says when the folder answers again.

You can stop and start Depaper while the share hangs, as often as you want. An attempt counts only if it has read its file, so the file does not fail because of this. If you mount the share again at the same place, for example after `umount -l`, Depaper goes on with the new mount by itself. After the eighth time with threads that still hang in the old mounts, it needs a new start for this.

If only one file hangs and the share is fine, all other files from the folder wait for it. Take it out of the folder then, and start Depaper again. If a file only needs more than 60 seconds for a block each time, its import fails after the third time, and the others go on.

A share can also give an error that says that its server is away, for example "Host is down". SMB does this about three minutes after the server is gone, and after 10 seconds for each later call, unless the share is mounted with `hard`. When the server is back, a call that has waited can get "Resource temporarily unavailable". Then the files wait in the same way, and Depaper tries the folder again after a minute, each time with another file. So one file that always gives such an error waits behind the others, and does not fail. NFS with the option `soft` gives "Input/output error". A damaged disk gives this error too, so the import fails, and Depaper tries the file again at its next start.

The share can be away when Depaper starts. The start waits 3 seconds for an answer, in the container three times. Then it goes on without the folder, and the log says so. The web interface, the API and uploads work. When the folder is back, Depaper first asks what it asks at each start: can it write there, and does the folder lead to its own files? Only then it takes the first file. If one of the answers is bad, the log has the reason, and Depaper asks again at its next look. A folder that does not exist, or that Depaper may not write to, stops the start as always.

A process of its own asks the folder at the start. After a good answer, the server does not touch the folder until it works. Two kinds of a start can still hang, if the share stops to answer in just this moment:

- A start of the container as root, because root gives the files in the folder to the user of the server.
- A start with a setting in a [secret file](settings.md#secret-files) that only root can read. The other process cannot read it, so the server asks the folder again itself.

This is only for the consumption folder. Without an answer from the media folder or the data folder, Depaper does not start.

### A file without an end

A scanner can make a pause in the middle of a file, or lose its connection. The first half of a PDF file or of a picture can look like a document of its own. So when nobody has changed a file for the seconds in `PAPERLESS_CONSUMER_STABILITY_DELAY`, Depaper first looks for its end. If the end is missing, the file waits, and the log says so.

- When somebody writes to the file, the delay begins again, and then Depaper looks for the end once more.
- After five minutes without a change, the file is imported as it is. If a part of a picture is missing, the [task says so](#what-an-import-does).
- The five minutes begin when Depaper sees the file with this size and this time first. A file on a local disk that nobody has changed for so long before the server starts does not wait again. The clock of a network share can be wrong, so there it waits again after each start.

This is about PDF files, all kinds of pictures, and the new office files, such as `.docx` and `.odt`. Nobody can see the end of a text, a table in CSV, a mail or an old office file such as `.doc`.

Some good files seem to have no end, and are imported five minutes later. Such a file has more than 4 KB of something else behind its end. Many phones write a short film behind a JPEG picture. Depaper knows this form, and does not wait. A phone with another form makes each of its pictures wait.

Uploads and the attachments of mails do not wait, because they have an end by themselves.

### When Depaper deletes a file

Depaper deletes a file in this folder only if it has just made certain that this file is the imported one, and that the archive has its own copy. The same holds for a duplicate that `PAPERLESS_CONSUMER_DELETE_DUPLICATES` refuses.

- **The file.** A scanner can put its next paper under the same name at any moment, and a share can show the old file for a second after that. So Depaper first renames the file to a name like `.depaper_1f3a5c7e_…_scan.pdf`. Then it opens the file with this name, and deletes it if it is the imported one. The number, the size and the time of the file say so. Some file systems, for example a mount of rclone, change the number or the time with the name. Then Depaper reads the file and compares its checksum with the one of the import. Another file gets its name back, and it becomes a document. If the name is taken by then, the file gets a name like `scan-1.pdf`, and the log says so.
- **The copy.** The stored file must be there after the file in the folder has lost its name. Depaper also puts an empty file beside the stored one for a moment. If this one appears in the consumption folder, the two folders are the same one, and the file stays.

The deletion happens beside the queue, a moment after the task has ended. If it is not possible now, the file stays and Depaper tries it again, at last every five minutes. Without the right to write to the folder it does not try again.

An imported file that has to stay gets its old name back. If another file has this name, or if the file system can give it back only over another file, it gets a name like `scan-depaper-1f3a5c7e.pdf`. Depaper writes this name into the database first, so the file does not become a second document, also if the server stops between the two steps. The file keeps this name in each further attempt.

If a server stops in the middle, a file with a name of Depaper is left. The database knows which file this is, and the next server goes on with it 30 seconds after its start. A file with such a name that the database does not know gets its old name back, and is imported like every other one. Depaper does not say in this case whether the archive has its content, because somebody who may only write to the folder could find out in this way what others have stored.

One case is left: a program that has the file open since before the rename, and writes between the last look and the deletion, loses what it writes. These are some thousandths of a second.

A program can also write other content of the same size into the file and give the file its old time back. During the import, Depaper sees it, because the system keeps a second time that no program can set. This import fails, and at most five minutes later the file gets another one. After six such failures it waits for a new size, a new time or the next start. In these cases Depaper sees nothing, and the document can have parts of both contents, or the new content is lost:

- between the import and the deletion
- on an SMB share of Samba, which gives the time of the content also as the second time
- when a program on the computer of Depaper has mapped the file into its memory

A new file under the old name at each of these moments is part of the tests. On an SMB share, a scanner that replaced its files all the time lost none in five runs with 160 files each. NFS has no result, because the mounts of the test broke. If you use a scanner over NFS, let it give each file another name.

### When a file stays in the folder

| What the log says | What to do |
| --- | --- |
| The import failed, with a reason. | Correct the cause, and restart the server: each start tries such a file once more. A new content or a file that you take out and put back is tried at once. A new time of the file alone is no reason. |
| The server ended three times during the import, each time after it had read the file. | Perhaps the file is the reason. A start does not try it again. Take it out of the folder and put it back while the server runs. |
| The file is in the archive, and Depaper could not delete it. | Delete it yourself, and give the server the right to write to the folder. Depaper does not import the file again. |
| The file is a link, or no regular file. | Put the file itself there. For a folder on another disk, use a mount. |
| The file was imported, and the archive has no copy of it now. | Somebody has deleted the document for good before the file was gone. Depaper does not import the file again by itself. Delete the file, or take it out of the folder and put it back while the server runs. |
| The file or the folder belongs to an archive. | Depaper leaves it alone. Give the consumption folder [a place of its own](#where-the-folder-can-be). |
| The file has changed during each of its last six imports. | Something writes to it again and again and gives it its old time back. Let this program write the file somewhere else, and move it here when it is complete. |
| The archive does not take the file, with a reason. | Depaper tries it again, after some time only every five minutes. All other files go on. The reason comes from the database, so look at its log too. |
| A pattern needs too many steps for the name. | Write the pattern in a simpler way, or rename the file. Depaper does not guess whether you want this file. |

If the log says nothing, look at the ending of the name and at the list above.

### Several watchers

`document_consumer <folder>` watches another folder by hand, see [commands.md](commands.md). The database notes each file, so only one of several watchers takes it, and the server that has imported it deletes it. The note has the full path of the file. So these rules hold for several servers with one database, and for a command in another container:

- The folder must have the same path everywhere. If two servers see one folder at different paths, Depaper cannot know that it is the same file, and one file can become two documents.
- Two different folders must not have the same path. Each server would take the files of the other one for gone.
- The server that imports needs the folder too, because it reads the file there.

## Where the result is

The task has the result. `GET /api/tasks/?task_id=<answer of the upload>` finds it. The status goes from `pending` to `started` and then to `success` or `failure`. A failure has a reason that begins with the name of the file.

A user with the permission to view tasks sees their own tasks and those without an owner. Staff and superusers see all. A task about a document that the reader cannot see tells neither its number nor its title nor the name of its file. There is one exception: the owner of a task always sees the name and the values that they sent.

In the web interface, the page `/tasks` shows all tasks with their results, also of files from the folder. A task that failed stays there until somebody dismisses it.

An open page hears of each step through the [live connection](live-connection.md#status_update).

A failure of the installation is not a failure of the file. When Tesseract is missing, a disk is full or the media folder is read-only, the reason says so.

While the database does not answer, an import waits and goes on later. It does not lose its work. If the database answers others and ends the connection at the same step five times, the import fails, so that the queue goes on.

### The file after a failure

First check for `stored: true` in the task result. A failed
[post-import script](#import-scripts) leaves a saved document. Do not
upload it again. The recovery steps below apply to an unfinished import.

Depaper deletes a file only after a success, or when it refuses a duplicate, because the archive has the file then. It reads the stored file before it refuses one. A document whose file is missing, damaged or at the place of another document does not count. After every other failure the file stays, also when a program calls it damaged: a new version or another setting can perhaps read it. The app that sent it has perhaps deleted its own copy after the answer.

- A file in the consumption folder stays where it is, see [when a file stays](#when-a-file-stays-in-the-folder).
- An upload stays in the folder `depaper-imports` in the data folder. Its name there is a random number.

The reason in the task ends with the place of the file in the data folder. Only the log has the full path. The filter `result` of `/api/tasks/` does not search the place, because the digits of a random name would fit the number of any document. Depaper does not try an upload again by itself, and it never deletes it. This is what an administrator does:

1. Find the failed tasks on the page `/tasks` under "Needs attention", with `GET /api/tasks/?status=failure`, or in the log with the words "Depaper keeps the file".
2. Remove the cause that the reason names, for example a full disk or a missing language.
3. Upload the file again. The document belongs to the user who does it. Set `kept` to the path in the log, for example `/usr/src/paperless/data/depaper-imports/` and the number, and `name` to the name of the file in the task. [Make a request](api.md#make-a-request) explains `api` and `$server`:

   ```sh
   api --form "document=@$kept;filename=$name" "$server/api/documents/post_document/"
   ```

4. Delete the kept file when the new task has the status `success`, or when nobody needs the file.

The file can also be one that Depaper made itself, in a [change of pages](documents.md#changes-of-the-pages). Then the old document stays in the archive, so you can do the operation again and delete the kept file.

At each start, the log has the number and the size of the files that wait for no import. They need space on the disk. An upload is refused when less than 512 MiB are free, so they cannot fill it.

### A media folder without the documents

A volume that is not mounted looks like an empty folder. An import would store its files there, and they would be gone when the volume is back. So Depaper looks for the originals of its documents at each start and before each import. If none of them is there, the server does not start, and a running server fails the import and keeps the file. The message names the folder, or the newest file that is missing. The takeover of an old database has the same [rule](decisions/takeover.md).

One original is enough, because single files can be lost. If the newest five are missing and older ones are there, the log has a warning. If all files are lost for good and you still want to read the texts, create the folder in the message, and then an empty file with the name in the next message.

### Long texts in a database

Depaper accepts up to 64 MiB of text for one document. The database stores both
the original text and a form for searches. For texts larger than 1 MiB, Depaper
writes the two forms separately in one transaction. Other readers always see
them together. With SQLite, allow space in the [temporary folder](#the-folder-for-temporary-files)
for one more copy of the extracted text during an import. Depaper uses it for
the history and for retries, and releases it after the import.

On MariaDB, Depaper still checks that both forms together fit into
`max_allowed_packet` with room for the rest of the statement. With the default
of 16 MiB, this usually allows a little less than 8 MiB of text. Some letters
take more bytes in the search form. If the limit is too low, the import fails
with the reason and the queue moves on. See [settings.md](settings.md#database)
for how to raise the limit.

PostgreSQL ends an import when one statement needs more than 60 seconds to arrive, for example with 30 MB of text and a connection that carries 400 kB/s. Depaper keeps the file.

### The folder for temporary files

`PAPERLESS_SCRATCH_DIR` is the place for the parts of a document during its import, by default `paperless` in the temporary folder of the system. Each import has its own folder there, and only the user of Depaper can look into it. Choose a folder on a local disk: Depaper starts all programs for documents one after the other, so a network share that does not answer holds up every import.

### Ubuntu without a container

Ubuntu 26.04 lets qpdf open files only below the home folders, `/tmp`, `/var/tmp`, `/mnt` and `/media`. With `PAPERLESS_SCRATCH_DIR` in another place, the import of a PDF fails, and the reason names the security profile. The file is kept. The [decision about the engines](decisions/document-engines.md) has the details. This line in `/etc/apparmor.d/local/qpdf` allows the scratch folder `/srv/depaper/scratch`:

```
owner /srv/depaper/scratch/** rw,
```

Then load the profile again with `apparmor_parser --replace /etc/apparmor.d/qpdf`.

The media folder can be anywhere. If qpdf cannot open a stored file, and Depaper can, then qpdf gets a copy in the scratch folder. This happens for the [changes of the pages](documents.md#changes-of-the-pages) and for the properties of a file. The copy goes away at the end of the work, and needs free space until then. The log says once after each start that qpdf gets copies. A line for the media folder, such as `/srv/depaper/media/** r,`, makes them unnecessary.

## Limits

One user cannot fill the disk or the queue for all others, and a large file does not need memory.

| What | Limit | Answer |
| --- | --- | --- |
| Size of one upload | none. `DEPAPER_MAX_UPLOAD_SIZE` sets one, in MiB. A proxy in front of Depaper often has its own. | 413 |
| Free space in the data folder during an upload | 512 MiB stay free, because the database is often on the same disk | 507 |
| Uploads of one user at the same time | 20. More of them wait for a place | |
| Imports of one user that wait, with the new files of a [change of pages](documents.md#changes-of-the-pages) | 10,000 | 429, or the change of pages fails |
| New files of one change of pages. `rotate/` and `remove_password/` count each document | 10,000 | 400 |
| All values of an upload beside the file, with the names of the fields | 1 MiB | 413 |
| Silence of the sender | 60 seconds | 408 |
| Time of one import | 30 minutes. `PAPERLESS_WORKER_TIMEOUT` sets another number of seconds, and 0 is no limit | the task fails |
| Time of the conversion of an office file or a mail | 5 minutes, or the time of one import if that is shorter | the task fails |
| Imports at the same time | 1 by default. [`PAPERLESS_TASK_WORKERS`](settings.md#imports) sets the limit | |

A change of a document, a tag or another object also gets the answer 507 when the disk of the database or of the documents is full. Nothing is changed then, and the log names the reason.

An upload is written to the disk while it arrives. The answer comes after the file and the task are safe on the disk. The recognition of text never delays an answer of the API.

## A stop at any moment

The server can end at any moment: a restart, a power failure, a full memory. After the next start, each file is one complete document, or it is still there and its import starts again. A user never gets a document without its files, and never two documents from one file.

- **A file that waits** stays in the folder `depaper-imports` in the data folder (`PAPERLESS_DATA_DIR`). Depaper needs this folder with every database, also with PostgreSQL and MariaDB, and does not start if it cannot create it. The folder belongs in every backup of the data folder. Do not delete files there while tasks wait. The new files of a [change of pages](documents.md#changes-of-the-pages) wait there too, and with `remove_password/` this begins before the operation itself starts.
- **An upload that did not end** has no answer and no task. The next start removes what arrived. If only the answer is missing, the task can be there. A client with a [key](#send-a-file-again) sends the file again in both cases.
- **An import that ran** gets the status `failure` with the reason that the server ended. A new task starts from the beginning, so the list shows both, and the first one names the second one in `next_task_id`. This happens at once with SQLite. With PostgreSQL and MariaDB it takes about 30 seconds, because a server that lost only its connection must stop first. It takes about 90 seconds when a computer loses its power or its network: the database ends such a silent connection, and a transaction in it, after one minute. A server that hangs, or a paused container, can also hold the lock of the media folder. Then the others wait until it goes on or ends, and the log names the lock.
- **A server that hangs in the middle of a transaction** keeps its locks in the database for up to 60 seconds. Then PostgreSQL or MariaDB ends the transaction. During that time, a request to change the same document or user waits up to five seconds for the lock. If the change rolls back, the answer is 503 with `Retry-After: 5`. A sign-in on MariaDB can wait behind a change of the same user until that request gives up. Imports keep the usual wait for the database.
- **After three attempts**, no fourth one follows. Perhaps the file itself ends the server. The reason of the last task has the place of the file, and Depaper keeps it there. Until then, no other import runs beside a second or third attempt, so one file does not use up the attempts of others.

How this works: the media folder and the database are two systems, and no transaction covers both. So an import writes a note into `depaper_unfinished_imports` before it stores a file. The note has the names of the files, and the number, the size and the time of each one on the disk. The import knows them before a file has its final name. So a later start deletes only files of this import, and not a file that paperless-ngx has stored under the same name in the meantime. It also asks whether a document, a removal or an old database knows the name, and then the file stays. The transaction that creates the document changes the note: from then on, the files belong to the document, and the source can go. Whoever finds a note without a running import does what the note says. If that fails for one import, the log has its number and the reason, and the server goes on with the others. The files get their names only when they are complete and on the disk.

Several servers can use one database. They need the same data folder and the same media folder, because any of them can import a file that another one received. Nothing checks this. With another data folder, an import fails with the reason that the file is not there, and the file stays in the folder of the server that received it. Each server has a lock in the database, and a task belongs to the server that took it. When a server loses the connection, it stops its imports after 20 seconds, and another one starts them 30 seconds after the end of the lock. The document is created in the same transaction that ends the task. This transaction fails if the task belongs to somebody else now, so even a computer that slept for an hour cannot create a second document.

With SQLite, the lock is a file beside the database. The file system of the data folder must support file locks, or the server does not start. Some network file systems answer without a real lock. Do not start two servers there.

## Add a source

A source that has the content in its hands, for example an attachment, calls `Imports::add` in [`crates/core/src/import`](../crates/core/src/import/mod.rs). It does nothing else with the archive.

```rust
let mut received = imports.receive(&Actor::system(), size).await?;
received.write(part).await?;
let import = Import {
    file: received,
    name: "scan.pdf".into(),
    trigger: Trigger::EmailConsume,
    target: ImportValues {
        tags: vec![tag],
        ..Default::default()
    }
    .into(),
};
let task_id = imports.add(&Actor::system(), import).await?;
```

- **`Imports::receive`** gives a place in the data folder. Nothing remains if the source stops before `add`.
- **A file that belongs to a user** stays where it is. [`FolderFiles::offer`](../crates/core/src/import/folder.rs) writes the task and a [note about the file](database-tables.md#main-choices) in one transaction, so nobody takes it twice. It opens the file before that and compares it with what the watcher saw, because a share can show the size and the time of some seconds ago. The import reads the file once into a private copy, so a program that writes at this moment cannot change the document. The transaction that stores the document gives the row the state `imported`, and then [a worker of its own](../crates/core/src/import/removals.rs) for each folder deletes the file. So a share that hangs at this step stops no import. Everything that an import itself does in the folder goes through `Shares::visit` in [`shares.rs`](../crates/core/src/import/shares.rs), which leaves a thread behind that hangs. The row leads to the file at each moment: before the file gets another name, the row gets it. `SourceFolder::remove` in [`crates/storage`](../crates/storage/src/removal.rs) is the only function that deletes a file there. `depaper-consumption` finds the files. It never opens, changes or deletes one.
- **The actor** is who acts. `add` needs the permission to add documents, and the actor must see each object in the values. The mail fetcher is `Actor::system()`.
- **`owner_id` in the values** is who gets the document and the task. It is not the actor: a mail rule can give its documents to a user.
- **An error of `add`** means that there is no task, and the file is where it was. Only the upload checks the type of the file at this moment, so that the sender gets an answer. For other sources, the task fails later and has the reason.

A step that changes values during the import, such as the [rules of tags](matching.md#how-it-works) or a [workflow](workflows.md#when-they-run), belongs into `import` in [`work.rs`](../crates/core/src/import/work.rs), before the files are stored. `tell` in the same file says to open pages that a step begins, see [live-connection.md](live-connection.md). Keep slow work out of the last transaction, because all imports wait for each other there.

## Another kind of background work

`depaper-tasks` runs every kind of task. An import starts again after an interruption, and so do a new reading of a document and the ZIP file of a [bundle](share-links.md#bundles). All other kinds only get the status `failure`, and the next scheduled time or a user starts them again. When the queue itself ends a task, for example at the time limit, it calls [`Work::failed`](../crates/tasks/src/queue.rs) in the same transaction. There a kind can write what belongs to its end.

A task that nobody can do now ends its work with [`Unfinished::Waits`](../crates/tasks/src/outcome.rs), and not with a failure. It goes back into the queue with the same number of its attempt. `Work::waiting` has to name it until it can start again. Otherwise the queue starts it again at once.

`Works` in [`work.rs`](../crates/core/src/work.rs) has everything that the queue does for users: the imports, the [changes of many documents](documents.md#many-documents-at-once), and the [changes of pages](documents.md#changes-of-the-pages). Add another kind there. `Archive::task_bell` wakes the queue after the commit that adds a task.

To add a regular job, write its function and add it in [`jobs.rs`](../apps/depaper/src/jobs.rs) of the program:

- `Jobs::with` is for a job whose runs users see as tasks. The function gets the task and returns what the record says at the end. `POST /api/tasks/run/` can start it as soon as it is there, if it is one of the three kinds for this endpoint.
- `Jobs::with_silent` is for a small job without a record. It writes to the log. A run that is due while the last one still works does not start, and the job runs again at its next time. Another server does not know about the run that works, so it can start one.
- In `depaper-config`, the setting with the schedule changes from `planned` to `used`, and `settings.rs` reads it with its default. [settings.md](settings.md#regular-jobs) lists it.

The rest is in [`Jobs`](../crates/tasks/src/jobs.rs): the time zone, missed runs, several servers and runs that wait too long. A job that has nothing to do ends with success.

## Tests

| File in `apps/depaper/tests` | What it checks |
| --- | --- |
| `imports.rs` | results, failures, duplicates, and changes at the same moment, on all three systems |
| `uploads.rs` | what the endpoint accepts and refuses |
| `served_imports.rs` | the way through the real server, and uploads while somebody kills it |
| `killed_imports.rs` | a process with the import that is killed at random moments. `DEPAPER_TEST_HITS` sets how many kills must hit an import |
| `consumption.rs` | files in the folder of a real server, also while somebody kills it, and the command |
| `folder_files.rs` | what Depaper remembers about a file of the folder: a failure, a new content, several watchers |
| `live_imports.rs` | who hears of each step, and that there is one last message |
| `engines.rs` | PDF files, pictures, office files, mails, broken engines and a full disk. `cargo xtask check --engines` runs it |

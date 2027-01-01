# Test documents

Synthetic documents for the tests of Depaper: digital PDFs, scans, pictures, three damaged files and PDFs with rare constructs. The text is invented, so no test needs a real letter.

To create all the small sets in one run, use a new directory and run the following command at the repository root. In addition to the usual build tools it needs OpenSSL and qpdf.

```sh
sh crates/test-documents/make-samples.sh target/import-examples
```

Look in `ordinary` for the PDFs, pictures and office files. The [import catalog](imports.md) gives the expected results, page counts and dates for each ordinary PDF and picture. The other five directories are named after the examples below. Upload the documents only. The JSON files describe them. Keep the two PDFs with a signature or password out of byte comparisons between runs. For thousands of records use the [separate archive generator](#archives-for-speed-tests).

To make just the ordinary set, use this command.

```sh
cargo run -p depaper-test-documents -- <folder>
```

This writes the ordinary PDFs and pictures into the folder, with their expected facts in `facts.json`. The list gives the kind and the size of each page, and each word with its place. A page with the wrong text of an earlier recognition also has the list `wrong_words`. Tests in Rust call `depaper_test_documents::create(<name>)` and get the same facts as values. `src/lib.rs` has the list, with one sentence about each document.

## Rules

- The ordinary set has the same bytes on every system. A test compares them with `tests/checksums.txt`. After an intended change, the test prints the new list.
- Random dots and grains come from a generator with a fixed start value.
- Places are in points from the top left corner of the upright page. A box of a word reaches from the top of the capitals to the bottom of the descenders.
- A new document needs a reason: a case that no other document covers.
- Large files are made when they are needed and are not committed.

## Office files

The usual command also writes `office.json` with the names, dates, page counts and expected text of the eight office files. To create only these examples, give this command a new directory.

```sh
cargo run --locked -p depaper-test-documents -- office target/office-samples
```

Look for the words under `shown` on the pages. The words under `hidden` come from comments, notes and other parts of the text. All eight files have the date December 23, 2013. Expect two pages in each file except `plan.odg`, which has three. None has a barcode.

`office` has three office files, made part by part in code: `letter.docx`, `table.xlsx` and `talk.pptx`. `open` has three of OpenDocument, made in the same way: `table.ods`, `talk.odp` and `plan.odg`. ArcForge writes the parts in the given order with a fixed date. The first part in each OpenDocument file is the uncompressed media type. Each one comes with the list of words that must arrive in the text and on the pages. `pack` makes the file with ArcForge, so that a test can change one part before.

`old_sheet` makes `table.xls`, a table in the format of Excel 97 to 2003, record by record after the open specification of Microsoft ([MS-XLS] and [MS-ODRAW]). It has a chart, a picture, a text box, comments, a hidden sheet, and headers and footers. The functions for the single parts are public, so a test can build a table with a part that is damaged or that no reader knows.

`rich_text` makes `letter.rtf` with the words of `letter.docx`, written with the constructs of Word after the open specification of Rich Text. It also has a text box, a box with a cross and a list for a choice. `files/rich-text/textedit.rtf` is the file of another program: TextEdit of macOS 27.3 saved `textedit.html`.

## Files that grow

`growing` makes a PDF, a photo, letters, tables and a mail that have as much content as a test asks for. With `growing::SIZE`, this is more than ten gigabytes, and each file still has less than 60 MB. The content is one compressed block that comes again and again, so a file takes a moment and nothing writes the large content. With a few thousand bytes, each of them is a usual document that can be imported.

## Signed and locked PDFs

This example needs OpenSSL and qpdf. Give it a new directory. It writes one page in each PDF and describes the original pages in `facts.json`.

```sh
cargo run --locked -p depaper-test-documents --example protected_pdfs -- target/protected
pdfsig -nocert target/protected/signed.pdf
qpdf --requires-password target/protected/locked.pdf
qpdf --password=garden-sample --check target/protected/locked.pdf
```

- `signed.pdf` says where the key to a shed is. The signature covers the whole document. Check the signature with Poppler before and after import. The self-signed certificate is for this test alone. The key stays in a temporary directory that the generator removes. The key, signing time and signature change on each run.
- `locked.pdf` contains the sample inspection report dated March 14, 2025. The public test password is `garden-sample`. The encrypted bytes change on each run. The two qpdf checks should exit with status 0. Upload the locked file without giving the password.

### Observed imports

On December 28, 2026, we sent these ten files one at a time to empty archives through version 10 of the API. Depaper and paperless-ngx v3.6.3 both imported all ten files. Every original download matched the upload byte for byte. The reference ran with Apache Tika 3.3.1.0, Gotenberg 8.38 and `PAPERLESS_OCR_OUTPUT_TYPE=pdf`.

The office dates and page counts agreed. Depaper found every listed word in the text. The reference omitted `Muster` from the XLS and ODS tables and both `☒` and `Choiceword` from the RTF letter. All the other listed words appeared.

Both servers kept the locked PDF with no text or page count. Both reported one page for the signed PDF. Depaper extracted the sentence and the reference returned empty text. Both used the day of import for both PDFs.

## Other generators

`contract` makes a contract with numbered paragraphs, and with usual text between them. It has the same words as a Word file and as Rich Text in the way of Word, LibreOffice and WordPad. A program that counts the entries of a list wrongly shows other numbers in one of them.

`mail` makes a mail of a shop, line by line: plain text, HTML with tables in a table, a picture, and an attached PDF.

`letters` makes the letters of an invented household, any number of them, as texts without a page. It is for tests of what Depaper learns from documents. Each sender has a letterhead, a footer and own sentences, some write often and most of them rarely, and the text can have the errors of a bad text recognition. German, English and French are there:

```sh
cargo run -p depaper-test-documents -- letters german 60 30 1 700 > letters.jsonl
```

These are 700 letters of 60 senders, with 30 wrong characters in 1,000. The 1 is the start value: another number makes another household.

The names tell the group: `text-`, `scan-`, `page`, `photo-` and `picture-` are usual documents. `odd-` has PDFs that are allowed but rare, where a converter easily changes a page without saying so. `named-` has PDFs that name their fonts and do not contain them. `producer-` has files of real programs.

## Page order and scan resolution

Create two more PDFs outside the ordinary set. Give the command a new directory with an existing parent.

```sh
cargo run --locked -p depaper-test-documents --example page_samples -- target/page-samples
```

- `register.pdf` is a 300-page inspection register. The label on page 1 is `Room-001`. The last is `Room-300`. Check the sequence to catch a duplicate or a missing page even when the page count is right.
- `slips.pdf` is the same five by three inch note scanned four times, with no text layer. The images have 500 × 300, 1,000 × 600, 1,500 × 900 and 3,000 × 1,800 pixels. These give 100, 200, 300 and 600 dpi in order. Look for order number `48213` on every page.

Both should import. Neither has a date or a barcode. The accompanying `facts.json` lists the expected words and their positions on every page.

On December 28, 2026, an upload to the version 10 API of paperless-ngx v3.6.3 and one to a Depaper development build gave all 300 room labels in order. For the scans, both read the order number four times and reported four pages with English recognition. The reference needed `PAPERLESS_OCR_OUTPUT_TYPE=pdf` on this test system. With its default output type, it reported an error running Ghostscript for both the four scans and the single control scan `scan-gray.pdf`. Depaper read the four scans with its default output type.

## PDF uploads

The [import comparison](../../docs/list-speed.md#import-a-text-pdf-and-a-scan)
generates these two files on demand. To make them separately, use a new
directory with an existing parent.

```sh
cargo run --locked -p depaper-test-documents --example import_pdfs -- target/import-pdfs
```

- `delivery.pdf` contains one page of text. Search for `Orchard delivery`.
- `inspection.pdf` contains ten black and white scans at 200 dpi. Search for
  `Greenhouse inspection` and check for room numbers 48230 through 48239
  in order.

The tests and the upload client check the digests. If you change a sample,
check its appearance, text and page count before updating both checks.

## Text and CSV uploads

Run this from the checkout with a new destination. The directory must have an existing parent.

```sh
cargo run --locked -p depaper-test-documents --example text_uploads -- target/text-uploads
```

The example writes 13 invented files and a list in `facts.json`. Read the bytes from `file` and use `upload` only as the multipart file name. Never join `upload` to a directory. Two uploads differ only in case, two contain path separators and one has a name of exactly 255 UTF-8 bytes. The local names are distinct lowercase ASCII names.

Each file represents one page with no barcodes. `bytes` counts the original bytes. `contains` is text in the source encoding, including an end marker for the large file. `date` is the date printed in the source, or null if there is none. `accept` says whether the import should succeed. The text found by a server can differ from the source.

### Observed imports

On December 28, 2026, both paperless-ngx v3.6.3 and a Depaper development build received the same files in empty test archives with English as the recognition language. For each row, send one `document` to `POST /api/documents/post_document/` with API version 10 and no title or date. Wait for the task and read the document. For a refused upload, check the HTTP response instead.

Both servers accepted 12 files, completed all 12 tasks and reported `text/plain` for the stored documents. Both refused `nul.txt` with HTTP 400. “Upload day” below means that the server used the day of the test.

| File | Result on both servers unless noted |
| --- | --- |
| `english.txt` | `April.txt`, March 14, 2025 |
| `german.txt` | `april.txt`, upload day |
| `french.txt` | Spaces in the name stayed, upload day |
| `czech.txt` | Accents and the emoji stayed, upload day |
| `russian.txt` | Only `spring.txt` stayed after the forward slash, upload day |
| `arabic.txt` | Only `meter.txt` stayed after the backslash, upload day |
| `chinese.txt` | All 255 bytes of the name stayed. Depaper read March 14, 2025. The reference used the upload day. |
| `japanese.txt` | The name stayed. Depaper read March 14, 2025. The reference used the upload day. |
| `table.csv` | The UTF-8 accents stayed. |
| `legacy.txt` | Both Windows-1252 characters outside ASCII became replacement characters in the text. |
| `legacy.csv` | The accented letter and both euro signs became replacement characters in the text. |
| `nul.txt` | Refused because the text contains a NUL byte. |
| `large.txt` | The text had 4,200,018 characters and included the last line. |

All eight dated examples kept their original sentence in the extracted text. Depaper recognizes [dates with year, month and day markers](../../docs/imports.md#the-date-on-the-paper) even with English selected. The encoding tests describe extracted text only. Keep the original bytes for any later decoding test.

## Archives for speed tests

Create the same test data for the two servers with one command. The last argument must be a new directory. Its parent must exist.

```sh
cargo run --locked -p depaper-test-documents --example sample_archive -- 20000 target/sample-20000
```

Choose `1000`, `20000` or `100000`. The output is a directory in the export format of v3.6.3. It includes a manifest, UTF-8 originals and WebP thumbnails. A run with 20,000 documents needs about 410 MiB for the export alone. Wait for the final count. If a run fails, use a fresh directory for the next run.

1. Prepare an empty, disposable installation for each server. Keep each data and media directory separate. Make the same export available to each server.
2. Run `document_importer` on the directory. For example, with Depaper and the test installation's settings, run `depaper document_importer target/sample-20000`. Allow time for the search index to catch up before timing searches.
3. Use the [password command](../../docs/commands.md) in each test installation to set a local password for each account. Neither account has a usable password in the export. Neither is an administrator.
4. Compare the document counts. `sample-owner` owns every document. `sample-reader` can view exactly ten, evenly spaced through the list. For 20,000 documents their IDs are 2,000, 4,000 and so on through 20,000.

Each document has three of the 100 tags. Dates cover twelve months. The originals use 128 invented letters with a different reference number at the end of each file. A thumbnail shows the beginning of the letter. This set tests lists, search and permissions. Use the individual scans above to measure OCR.

## Mail imports

Create the messages in a new directory. No mail account or outgoing connection is needed.

```sh
cargo run --locked -p depaper-test-documents --example mail_samples -- target/mail-samples
```

Upload each file as a document. These are the expected results in UTC.

| File | From | What to look for | Pages | Date |
| --- | --- | --- | --- | --- |
| `plain.eml` | `store@example.test` | `Blue cabinet` in the plain text | 1 | 2026-02-04 |
| `order.eml` | `shop@example.test` | `Plainword` and `Htmlword`, a picture in the HTML and a PDF attachment | 2 | 2026-02-03 |
| `broken-date.eml` | `store@example.test` | `Green cabinet` despite an invalid Date header | 1 | Day of import in Depaper |
| `sealed.eml` | `lockers@example.test` | The subject `Locker assignment` is visible. The body marker `Violet locker` stays private. | 1 | 2026-02-05 |

All four uploads succeeded in Depaper and in paperless-ngx v3.6.3. The page counts and marker words agreed. The reference assigned 1900-01-01 to the invalid date. See the [decision about mail dates](../../docs/decisions/office-files.md). The reference run used Apache Tika 3.3.1.0, Gotenberg 8.38 and PDF output on an isolated network. Without the two services it accepted each upload but all four jobs failed.

The shop message uses the layout of `mail::order()`. The sample replaces its placeholder attachment with the one-page `text-base-fonts.pdf`. The two pages in the table are the message itself.

[`envelope.b64`](files/mail/envelope.b64) is one fixed S/MIME envelope. We used OpenSSL CMS with a temporary self-signed recipient to encrypt an invented text and checked that it decrypted to the same bytes. Only the encrypted envelope is stored. The key was discarded. Reusing the envelope keeps the example deterministic.
## Files that are not made by code

`fonts/` has two fonts of the [Liberation Fonts](https://github.com/liberationfonts/liberation-fonts) 2.1.5 under the SIL Open Font License 1.1, see `fonts/LICENSE`. They are only used here and are not a part of the program.

`files/producers/` has PDFs of the usual programs, because each of them writes fonts and text in its own way. The source of each file is beside it. `<name>.words` has the size of each page and each word with its place. The places in the three files of Chrome and Chromium come from the page that the browser printed, the other ones from `pdftotext -bbox` of poppler. The words are written as a reader sees them, in the order of reading. A program can find other characters for them: in `xelatex.pdf`, the letters "ffi" are the ligature U+FB00 and an "i".

| File | Made with | Fonts in the PDF |
| --- | --- | --- |
| `chrome.pdf` | Chrome 159 on macOS, `--headless=new --no-pdf-header-footer --allow-file-access-from-files --print-to-pdf` | TrueType with Identity-H, Type 3 for the signs |
| `chrome-arabic.pdf` | the same | TrueType with Identity-H, with `ActualText` around single letters |
| `chrome-hebrew.pdf` | Chromium 156 on Debian 13, the same options | TrueType with Identity-H |
| `macos.pdf` | macOS 27.3, `swift macos.swift <folder with the fonts>` | TrueType with MacRomanEncoding |
| `libreoffice.pdf` | LibreOffice 26.8, `soffice --convert-to odt`, then `--convert-to pdf` | TrueType as symbols, without an encoding, Type 1 |
| `latex.pdf` | pdfTeX 1.40.26, `pdflatex` | Type 1 with own encodings |
| `xelatex.pdf` | XeTeX 0.999996 and xdvipdfmx 20240305 of TeX Live 2025, `SOURCE_DATE_EPOCH=1735689600 xelatex` | OpenType with CFF outlines and Identity-H (`CIDFontType0`) |
| `cairo.pdf` | cairo 1.18.4 and Pango 1.56.3, `python3 cairo-pages.py cairo.pdf` | TrueType with WinAnsiEncoding, Type 1C |

There is no file of Microsoft Word here, because the program was not available. `text-tagged.pdf` only imitates the constructs that Word usually writes: a simple TrueType font beside a Type 0 font, marked content, a structure tree, graphics states and a transparency group. Real files come from the tests of other projects: `tools/install-word-files.sh` downloads 14 of them from pinned commits. Some of them name their author, and Word embeds parts of fonts that are not free, so they do not enter this repository.

The PDFs contain parts of these fonts: Liberation, Noto Naskh Arabic and Noto Color Emoji under the SIL Open Font License 1.1, and Latin Modern 2.005 under the GUST Font License 1.0.

`files/page.heic` shows the same page as `page.png`. No library with a permissive license writes this format, so it was converted once on macOS 27.3, with `page.png` from this crate:

```sh
sips -s format tiff -m "/System/Library/ColorSync/Profiles/sRGB Profile.icc" page.png --out page.tiff
sips -s format heic -s formatOptions 50 page.tiff --out page.heic
```

`files/photo-profile.heic` was made in the same way from `photo-profile.jpg`, with its color profile:

```sh
sips -s format heic -s formatOptions 50 photo-profile.jpg --out photo-profile.heic
```

`files/colors-422.heic` is a slope of colors in the form 4:2:2, which Depaper refuses. `heif-enc` of libheif 1.23.7 with x265 4.1 wrote it on Debian 13:

```sh
python3 -c 'print("P3 256 192 255", *(v for y in range(192) for x in range(256) for v in (x, y, 255 - x)))' | pnmtopng > colors.png
heif-enc -q 50 -p chroma=422 colors.png -o colors-422.heic
```

`files/recognition/` has a page in Arabic, Hebrew, simplified Chinese and Japanese for text recognition, with 200 dpi. The `.words` files have the same form as those of the producers, with boxes around the ink. In Chinese and Japanese each line is one word, because these scripts have no spaces. All four were drawn with cairo 1.18.4, Pango 1.56.3 and Pillow 11.1.0 on Debian 13:

```sh
python3 pages.py <folder>
```

The pictures show letters of Noto Naskh Arabic and Noto Serif Hebrew (Debian package `fonts-noto-core` 20201225) and of Noto Serif CJK (`fonts-noto-cjk` 20240730), all under the SIL Open Font License 1.1.

`files/picture-cmyk.jpg` shows the same page as `page.png`, and a red box. The library that writes the other JPEG files has no CMYK. Pillow 11.1.0 with libjpeg-turbo 2.1.5 made this file from `page.png` of this crate:

```sh
python3 picture-cmyk.py page.png picture-cmyk.jpg
```

`files/tiff/` has small TIFF files of rare kinds. All files whose name begins with `lines`, `colors` or `gray` show the same picture as the file with only this name. libtiff 4.7.0 wrote them, so they show whether Depaper reads what another program writes. Pillow 11.1.0 draws the pictures:

```sh
python3 make.py <folder>
```

## Scans with barcodes

For #193 to #196, generate seven files and a list of the expected page labels and codes in `facts.json`. Use a new directory. No page has a date. The labels name the pages before the split. Count pages from 1, including a separator even if the importer later drops it. A reader can recognize a barcode without recognizing the words beside it.

```sh
cargo run --locked -p depaper-test-documents --example barcode_samples -- target/barcode-samples
```

All seven uploads should be accepted. Splitting and reading codes during import are planned in Depaper. On December 28, 2026, a development build with its default settings stored seven documents and returned every original unchanged. The TIFF had all three page labels in the text and no page count in the document record.

For the comparison we used the version 10 API of paperless-ngx v3.6.3 with PDF output and the following settings.

```text
PAPERLESS_OCR_OUTPUT_TYPE=pdf
PAPERLESS_CONSUMER_ENABLE_BARCODES=1
PAPERLESS_CONSUMER_BARCODE_TIFF_SUPPORT=1
PAPERLESS_CONSUMER_ENABLE_ASN_BARCODE=1
PAPERLESS_CONSUMER_ENABLE_TAG_BARCODE=1
PAPERLESS_CONSUMER_STORE_BARCODE_VALUES=1
```

| File | Printed codes | Observed result in the reference |
| --- | --- | --- |
| `stack.pdf` | Code 39 `PATCHT` on pages 2, 4 and 5 | Three documents with pages 1, 3 and 6 respectively |
| `keep.pdf` | QR `PATCHT` on pages 1 and 3 | Two documents, one with page 2 and one with page 4 |
| `lower.pdf` | Code 128 `patcht` on page 2 | One document with all three pages and the lowercase code |
| `scanner.tiff` | Code 39 `PATCHT` on page 2 | Two documents with pages 1 and 3 respectively |
| `labels.pdf` | Code 128 `ASN00123` and QR `TAG:invoice` on page 1, Data Matrix `TAG:meter` on page 2 | Both pages, serial number 123, both tags and three codes |
| `stock.pdf` | Code 39 `ASN00124` on page 1 | One page, serial number 124 and one code |
| `card.pdf` | QR `PATCHT` on the only page | **No document despite a successful task** |

Use a disposable archive. After splitting, downloads of the resulting documents returned only the parts. With `PAPERLESS_CONSUMER_BARCODE_RETAIN_SPLIT_PAGES=1`, the reference kept pages 1–2 and 3–4 of `keep.pdf` in two documents. Each had a QR code on its first page. It stored `card.pdf` intact.

We made the patterns in [labels.rs](src/barcodes/labels.rs) with the ZXing-C++ 2.3.0 command `ZXingWriter -size 0x0 -noqz Code39 PATCHT cut.svg` and the other formats and texts above. Each `#` marks a black module. Leave off the blank rows above and below the code and use one row for a linear code. The generator draws the bars and the page labels at 216 dpi. It needs no external program. The test checks the bytes of all seven files and the list.

The metadata tests also draw two QR codes (`ASN5` and `hello`) on separate pages and one sheet with Code 128, EAN-13 (`2000000000015`) and Data Matrix. Use the same command with `QRCode` or `EAN13`. These two files are outside the sample archive.

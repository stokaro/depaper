# Test documents

Synthetic documents for the tests of Depaper: digital PDFs, scans, pictures, three damaged files and PDFs with rare constructs. The text is invented, so no test needs a real letter.

```sh
cargo run -p depaper-test-documents -- <folder>
```

This writes all documents into the folder, and `facts.json` with the expected facts: the kind and the size of each page, and each word with its place. A page with the wrong text of an earlier recognition also has the list `wrong_words`. Tests in Rust call `depaper_test_documents::create(<name>)` and get the same facts as values. `src/lib.rs` has the list, with one sentence about each document.

## Rules

- The same version of the crate makes the same bytes on every system. A test compares them with `tests/checksums.txt`. After an intended change, the test prints the new list.
- Random dots and grains come from a generator with a fixed start value.
- Places are in points from the top left corner of the upright page. A box of a word reaches from the top of the capitals to the bottom of the descenders.
- A new document needs a reason: a case that no other document covers.
- Large files are made when they are needed and are not committed.

`office` has three office files, made part by part in code: `letter.docx`, `table.xlsx` and `talk.pptx`. `open` has three of OpenDocument, made in the same way: `table.ods`, `talk.odp` and `plan.odg`. Their bytes differ from run to run, because a ZIP file has the time of its creation. Each one comes with the list of words that must arrive in the text and on the pages. `pack` makes the file with ArcForge, so that a test can change one part before.

`old_sheet` makes `table.xls`, a table in the format of Excel 97 to 2003, record by record after the open specification of Microsoft ([MS-XLS] and [MS-ODRAW]). It has a chart, a picture, a text box, comments, a hidden sheet, and headers and footers. The functions for the single parts are public, so a test can build a table with a part that is damaged or that no reader knows.

`rich_text` makes `letter.rtf` with the words of `letter.docx`, written with the constructs of Word after the open specification of Rich Text. It also has a text box, a box with a cross and a list for a choice. `files/rich-text/textedit.rtf` is the file of another program: TextEdit of macOS 27.3 saved `textedit.html`.

`contract` makes a contract with numbered paragraphs, and with usual text between them. It has the same words as a Word file and as Rich Text in the way of Word, LibreOffice and WordPad. A program that counts the entries of a list wrongly shows other numbers in one of them.

`mail` makes a mail of a shop, line by line: plain text, HTML with tables in a table, a picture, and an attached PDF.

`letters` makes the letters of an invented household, any number of them, as texts without a page. It is for tests of what Depaper learns from documents. Each sender has a letterhead, a footer and own sentences, some write often and most of them rarely, and the text can have the errors of a bad text recognition. German, English and French are there:

```sh
cargo run -p depaper-test-documents -- letters german 60 30 1 700 > letters.jsonl
```

These are 700 letters of 60 senders, with 30 wrong characters in 1,000. The 1 is the start value: another number makes another household.

The names tell the group: `text-`, `scan-`, `page`, `photo-` and `picture-` are usual documents. `odd-` has PDFs that are allowed but rare, where a converter easily changes a page without saying so. `named-` has PDFs that name their fonts and do not contain them. `producer-` has files of real programs.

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

# Office files, mail and work on pages: the ArtCraft libraries

Issue: [#278](https://github.com/stokaro/depaper/issues/278). Date: 2026-12-24.

Approval: the owner decided on 2026-12-24 that the ArtCraft libraries take the place of Tika and Gotenberg for office files, and that missing parts are added there or in a fork. The owner also asked on that day to work through the backlog. All other points follow the recommendation of the issue and the measurements below, and the owner gives feedback after a test of the whole result.

[ArtCraft](https://github.com/storytold) is a family of document programs in Rust under "MIT or Apache-2.0": WordCraft, GridCraft, DeckCraft and PdfCraft, with common crates in craft-libs.

## Decision

| Work | Part | Decision |
| --- | --- | --- |
| Word and OpenDocument texts, RTF | WordCraft | use now |
| Excel tables | GridCraft, with an own page output, and an own reader for a part of `xls` | use now |
| OpenDocument tables | an own reader, and GridCraft with the own page output draws the pages | use now, see [OpenDocument tables](#opendocument-tables) |
| PowerPoint | DeckCraft, with an [own page output](#own-page-output-for-presentations) | use now |
| OpenDocument presentations and drawings | an own reader, and DeckCraft draws the pages | use now, see [presentations and drawings](#opendocument-presentations-and-drawings) |
| The HTML part of a mail (#117) | WordCraft | in use, see [mail](#the-html-part-of-a-mail) |
| HEIC pictures | `craft-heif` | use now, see [HEIC pictures](#heic-pictures) |
| Rotate, sort, split, merge and unlock PDF files (#92, #93, #217) | `organize` of PdfCraft | later, when it keeps form fields and attached files. qpdf stays, see [page operations](#page-operations) |
| Notes and marks, forms, signatures, blacking out | `annot`, `forms`, `sign`, `redact` of PdfCraft | later, after phase 1, if the editor of PDF.js is not enough, see [work in the browser](#work-in-the-browser) |
| The web version of PdfCraft | | do not use |
| Desktop application (#275) | the engine of PdfCraft with its own interface | later, with #275, if it can be used with a screen reader on each system |

Projects outside of ArtCraft that the issue named:

| Project | Decision | Reason |
| --- | --- | --- |
| [`office2pdf`](https://github.com/developer0hye/office2pdf) | do not use, a way out for `docx`, `xlsx` and `pptx` | It draws these three types well: 0.05 to 0.6 s, 62 MB, all fonts in the file. It reads no other type and gives no text for the search. A program of its own has 89 MB. |
| [`anydoc`](https://github.com/firecrawl/anydoc) | do not use | It gives the text of all types except `odg` in 0.01 s, without headers and footers, and no pages. The libraries that draw the pages give the text too. Its text recognition sends documents to a service on the internet. |
| [`xxun-odp`](https://crates.io/crates/xxun-odp) | do not use now | It made three slides out of an `odp` file, without the footer of the master. Its first version was one day old. [#299](https://github.com/stokaro/depaper/issues/299) has the details. |
| [DiaCraft](https://github.com/intergrado/diacraft) | do not use now | It drew an `odg` file without a lost word, with its own changed copy of craft-libs. [#300](https://github.com/stokaro/depaper/issues/300) has the details. |
| [`litchi`](https://github.com/DevExzh/litchi) | do not use | It reads files and draws no pages. It was not built. |

The import takes `docx`, `doc`, `odt`, `rtf`, `xlsx`, `xls`, `ods`, `pptx`, `ppsx`, `ppt`, `odp` and `odg`. [imports.md](../imports.md#office-files) describes what a person sees, and [what is missing](#what-is-missing) has the parts that a type loses.

### The boundary

The child process calls [depaper-office](../../crates/office). It supplies the file, the ArcForge directory for packaged documents and the log messages. It removes an unambiguous ZIP trailer from a temporary copy only. Each reader has a limit for the part that it asks for, and the child process has one for all of them together, so the adapter adds none. A damaged part does not refuse a file: Uturis goes on with the others and names what is missing. The [Uturis reader](https://github.com/stokaro/uturis/tree/main/crates/office) returns text, properties, PDF pages and a typed list of losses. Depaper keeps the worker limits, text comparison, text layer and PDF/A conversion. See [the record about engines](document-engines.md).

The libraries are always a part of the program. Until #116 they were behind a feature, and a job of CI of its own built them.

For PowerPoint and Excel, the worker gives Uturis ownership of the input buffer. Uturis reads the pictures and releases the buffer before drawing the pages. It reads the words for comparison from a binary PowerPoint file before that step. The ArcForge directory still serves individual parts from disk. For ODP, ODG and ODS, the worker only reads the first eight bytes and supplies the directory.

`depaper-office` also says what a file is, see [the type of a file](#the-type-of-a-file). The converter has a time limit of 5 minutes, or the limit of one import if that is shorter. The usual limit of 30 minutes is made for the text recognition of long scans, and a file that needs more than 5 minutes here was made for that.

The PDF of the converter then goes through `Processing::process` like the PDF of a user. So the archive file, the checks of each page and the report are the same.

### The type of a file

`file` says what a file is, for every upload and every import. It looks only at the first parts of a file, so it has no clear answer for some good office files, and for all newer ones with a password. The four answers are `application/zip`, `application/x-ole-storage`, `application/encrypted` and `application/octet-stream`. Then `depaper-office` looks at the list of parts, in a child process with 30 seconds:

- A package of Office 2007 names the type of its main part in `[Content_Types].xml`. A template and a file with macros count as the usual type, as `file` does it too. No macro runs, because the libraries have nothing that runs one.
- An OpenDocument file has its type in the part `mimetype`.
- A file in the format of Office 97 has a stream with a name of its program. A newer file with a password has the stream `EncryptedPackage`, and is refused with this reason.
- A table of Excel 2 to 4 has no container and starts with a record of its own. The converter refuses it with the reason for old files.

A ZIP file without one of these parts is no office file and is refused as before. With `PAPERLESS_TIKA_ENABLED=false`, Depaper does not look.

### Files that are not complete

A file whose text is lost without a report must not enter the archive as if it were complete. So:

- A type that is not good enough is refused with a reason.
- `missing` has one line for each kind of thing that the converter left out: pictures that cannot be read, letters without a font, pages after the limit. A line has the number of all, and at most 50 names.
- The text of a file has a limit of 64 MB, and a file above it is refused. A property of a file is cut after 10,000 bytes, and a file has at most 200 of them.
- `depaper-processing` compares the words of the text with the words on the pages, in both directions. For `docx`, `odt`, `rtf`, `pptx`, `ppsx`, `ppt`, `odp` and `odg` it also reads the words of the file itself, without the libraries, and looks for them in the text and on the pages. In the files of Apache POI, this found four `ppt` files that lose words, one of them 27. `xlsx` and `xls` files have no such comparison, see [what the tables lose](#tables). Words that are not there have a line with their number and the first 50 of them.
- WordCraft reads text boxes that stand inside each other only to the fourth level, and draws tables inside each other only to the ninth. Both cases have a line.
- An `odt` file can have a table of LibreOffice Calc inside of it, with its picture in a format that only LibreOffice reads. WordCraft draws an empty grid there. The file has a line with the name of the object, and one with its words.
- A Word file can take in other files (`w:altChunk`). Word files, web pages, plain texts and web archives come into the document. An RTF file comes in without its pictures. It has a line, and so do a web page with a picture from outside, a damaged file and another format. A web archive that names a picture without having it gets no line.
- GridCraft leaves out some pictures of a table and does not say so. A picture can be only an address, which Depaper never loads, or the area of a shape in an `xlsx` file. Each of them has its cell in the line about pictures. A picture in a group of shapes has only a general line.
- GridCraft makes the points of each picture and keeps them until the end, so a table with 60 photos of 1240 x 930 points needed more than 1 GB. Now Depaper takes the pictures out of the workbook before the pages are drawn, and GridCraft gets a small stand-in for each of them, in one color that says which picture it is. GridCraft keeps the points of the stand-ins too, so each has only one point. In a cell, it has the few points that give it the form of the picture, at most 65,536. GridCraft makes it as large as the cell and keeps up to 256 MB of these points, so pictures in cells need more memory than others. So GridCraft still decides the place, the size and the order. The crate in `crates/sheet-pdf` reads the picture when it writes the page. A photo in the format JPEG is the same file in the PDF, once for all pages. Another picture has at most 150 points for each inch, as before.
- One workbook can have 32,768 different pictures. The others are left out, each with its cell in the line about pictures.
- DeckCraft writes the day of the conversion into each date field of a slide. It would look like a date of the document, so Depaper puts the date back that the author saw. A `ppt` file has no such text. Its field is empty, and has a line.
- The libraries read a damaged part of a file up to the damage, and most of them do not say so. So Depaper reads the parts with text, the headers and the footers itself, and a file with a damaged part has a line. If the comparison is not possible, another line says so. This happened with 4 of the 1,198 files, and none of them is damaged: three have one byte after the end of the ZIP file, and one names a part twice. ArcForge refuses both, and the converter does not. Depaper finds no date and no properties in the three either.
- The comparison recognizes text part names without regard to ASCII case. It reads each entry by its actual name. A rejected or ambiguous name can leave a gap in the comparison. The report says when this happens. The reader accepts XML in UTF-8 and in UTF-16 with a byte order mark or an explicit UTF-16LE or UTF-16BE declaration.
- If the main Word document refers to a missing header or footer, the report marks that part as damaged. An unused reference in the list of relationships does not count. An external or ambiguous target leaves the comparison incomplete. The reader never fetches a target from the network. For the usual headers, footers and style sheet, it checks the XML root, element boundaries and attributes. Style names stay out of the word count.
- A slide that draws a placeholder for a missing picture reports it once, even if it also draws a shadow. Repeating the picture on another slide can add another warning. In an OpenDocument letter the check looks for frames in the body with an outside link and no local alternative. It does not check the pixels of the alternative. The report gives a picture count and leaves out the address. Neither check downloads pictures.
- An embedded workbook can contribute words to search while its picture is missing from the pages. For the main Word document and for PowerPoint slides, the report counts embedded documents and SmartArt diagrams without a preview separately from missing words. An image elsewhere on the page does not count as a preview. The check looks for an image entry in the package. It does not check the pixels of the result.
- The libraries describe some losses, and all reasons for a failure, only in sentences for their own developers. These sentences can have words of the document. So neither the log nor a person gets them. Depaper has its own text for each usual loss and one general text for the others, and eight reasons why a file cannot be read.
- The log has only numbers. It does not name letters without a font either, because a few letters in Korean or Chinese can be the name of a person.
- Comments with their authors, notes, hidden slides and hidden sheets are in the text and not on the pages, and each kind has a line. Deleted text of tracked changes is in neither.

A file with such lines is imported, because the original is stored too. The task has the lines in the language of the reader. The log has them without words of the document.

These differences are no loss and have no line:

- A number with at most three digits or a Roman number that only the pages have. These are the numbers of pages, lists and footnotes, which the program computes.
- A word that is divided at the end of a line, or that stands together with the number of a footnote.

If the pages have words and the text has less than a tenth of all words, the document gets the text of its pages too. An example is a table with nothing but one large text box.

A file is refused if most of its text did not arrive: at least 100 different words are neither in the text nor on a page, and these are more than half of all words. No file of [the measurement](#real-files) reaches these numbers. The worst is `KEY02.pptx`, which loses 55 of 69 words. The next one loses 27 of 609. Below 100 words, the line in the report is enough.

### Tables of Excel 97 to 2003

GridCraft reads the cells of an `xls` file, and leaves out what stands around them. It says so only for a part of it: the size of the paper, headers, footers, comments and links were lost without a word. So the crate [`uturis-old-sheets`](https://github.com/stokaro/uturis/tree/main/crates/old-sheets) reads the file a second time, and `uturis-office` puts what it finds into the model of GridCraft before the pages are drawn. The crate knows nothing about GridCraft, Depaper or documents.

| Part | What happens |
| --- | --- |
| Size and direction of the paper, edges, scale, order of the pages, page breaks | on the pages |
| Headers and footers | on the pages, and in the text. A picture in them is missing and has a line. |
| Comments | in the text with their authors |
| Pictures in PNG, JPEG and BMP, text boxes, rectangles, triangles, ellipses and lines | on the pages, and the words of the shapes also in the text. A damaged picture has a line. |
| Links | on the pages, but only to `http`, `https` and `mailto` addresses |
| Charts | not on the pages ([#348](https://github.com/stokaro/depaper/issues/348)). Their words are in the text, and they have a line. |
| Pictures in other formats, for example WMF and EMF, other shapes, buttons and lists, files of other programs, colors that depend on values, macros | missing, with one line for each kind |
| A shape that is filled with a picture, a pattern, a texture or several colors | without this area, and its text is black. A picture has a line. |
| The reading of Japanese words that Excel keeps beside a cell | missing without a line, because neither Excel nor LibreOffice prints it |

Excel does not allow each name for a sheet, for example not `2012/13`, but other programs write such names. GridCraft refuses the whole file then. So it gets the same sheets under other names, and the pages and the text have the real ones.

It is written from the open specifications of Microsoft, MS-XLS, MS-ODRAW and MS-OSHARED. Four open pull requests of craft-libs, 5087, 5174, 5182 and 5186, close a part of these gaps. They were read, and none of their code is here. They change the reader for the cells itself, so each update of the libraries would need them again. None of them has text boxes or the words of charts.

**The width of a column.** A file counts it in digits of its usual font. GridCraft takes 7 points of a screen for each digit, which is right for one font on a screen. On paper the digits of this font are wider, so a number that just fits in Excel became `####`. Depaper now measures the digit of the usual font of the file and changes the widths before the pages are made. This holds for `xlsx` too, see [the numbers](#tables). A picture or a chart that ends in a cell becomes wider with the columns. One with a size of its own keeps it.

**What the author cut away or hid.** Excel keeps the whole picture in the file when somebody cuts a part away. That part can be the one that nobody should see, so it is not on the pages, for `xls` and `xlsx`. The original file still has it. The rest is a new picture with as many points as the page shows, and a photo stays a JPEG with a quality of 90. So a table with cut photos needs no more memory than the same table with whole ones. All new pictures of a file together can have 128 MB, and a picture that has no room left is missing, with a line. A form such as `;;;` hides the value of a cell. The page does not show it, and the text has it, as it has the comments and the hidden sheets. A hidden 0 is not in the text, because many tables hide each 0 in this way.

### Rich Text files

WordCraft reads the words, tables and notes of an `rtf` file, and leaves out other parts without a word: pictures beside the text, shapes that it does not know, groups of shapes, formulas, embedded files, forms, and the properties. Many of them can be written in another way that WordCraft does read. So `uturis-office` reads the file first with the same splitter into words, `craft-rtf`, and gives WordCraft a changed copy. The original stays as it is.

| Part | What happens |
| --- | --- |
| Title, author, keywords, times and the other properties | read by Depaper, because WordCraft does not give them |
| Pictures in PNG and JPEG, in the text and beside it | on the pages |
| Pictures in WMF and EMF | on the pages. If WordCraft cannot do each step of the drawing, there is a line. |
| Pictures in the formats of Windows 3 and of the old Macintosh | missing, with a line |
| What the author cut away from a picture | not on the pages, as [in a table](#tables-of-excel-97-to-2003). A cut picture in WMF or EMF is missing and has a line, because nobody can cut it. |
| Text boxes, also those of Word 95 | on the pages |
| Other shapes with words, and words that are drawn as a picture (WordArt) | a plain box with the words |
| Level and upright lines | on the pages, as a flat rectangle, because WordCraft has no lines |
| Slanted lines and other shapes without words | missing, with a line |
| Groups of shapes | each member stands alone at the same place |
| Formulas | one line of text, for example `1/(10)` |
| Embedded files | the picture or text supplied for the page, plus [the words of supported files](#text-from-embedded-files) in search |
| Boxes and lists of a form | the chosen value, as `☐`, `☒` or the words |
| Fields without a saved result, for example a date | a line, also if the saved result is empty and the field shows a number or a date. The number of a page is calculated. A sign of Symbol, Wingdings or Webdings becomes the letter for it. |
| Headings, titles and quotes | the look that the file gives them. WordCraft would add its own color for the name of the style. |
| Numbers and bullets of lists | those that the file has as text beside each entry, on the pages and in the text. See below. |
| Levels of a list without a number | no sign. WordCraft shows a bullet, and LibreOffice writes each heading as such a list. If the sign is a word, there is a line. |
| Fonts such as `Arial CE` that do not say which letters they have | the name decides |
| Letters in UTF-8, KOI8 and other code pages that WordCraft does not know | read by Depaper with `encoding_rs`. A code page without a table there has a line. |

`file` knows a Rich Text file only if it begins with `{\rtf1`. Some programs write `{\rtf`, and the file is a plain text for `file` then. Depaper looks at the first word, so it is a Rich Text file.

**The numbers of lists.** WordCraft counts the entries itself, and it does not know which entries belong together. In a contract with usual text between its paragraphs, "§ 3" became "§ 2" without a line, and nobody sees such an error. Word, LibreOffice, TextEdit and WordPad save the right number as text beside each entry, for programs that know no lists. Depaper takes this text and makes a usual paragraph with the same indent out of the entry, so the search finds the numbers too. An entry without a saved number keeps the one of WordCraft. It has no line only if WordCraft certainly counts it right. So an entry has a line if the list goes on after other text, if WordCraft writes such a number in another way, for example "1-2", and if the file says something about its numbers that Depaper does not know.

Depaper counts the pictures and shapes itself and compares the numbers with the document of WordCraft. So a part that WordCraft leaves out has a line, also if nobody knows the reason.

The rules come from the open specification of Rich Text 1.9.1 of Microsoft and from looking at files. Several open pull requests of craft-libs work on the same gaps, for example 10776 and 10777 (pictures) and 5160 (words of shapes). None of their code is here. When the libraries can read a part, the change for it goes away.

### Results of formulas

Depaper shows the results that a file has and calculates nothing, because a wrong sum is worse than a missing one. GridCraft can calculate, and [#330](https://github.com/stokaro/depaper/issues/330) is about using it.

| File | LibreOffice 26.8 | Depaper |
| --- | --- | --- |
| a formula without a result, as `openpyxl` writes it | calculates | an empty cell, and a line with the number of these formulas |
| 0 as the result of each formula, and the request to calculate when the file is opened, as XlsxWriter writes it | shows the 0 | shows the 0, and has a line that the results can be wrong |
| `xls` with 0 as the result of each formula, as the Perl module `Spreadsheet::WriteExcel` writes it | calculates | shows the 0, and has a line that the results can be wrong |
| 0 or an empty text as the result of each formula, and no such request, as `xlwt` writes it into an `xls` | calculates | shows what the file has, and has a line that the results can be right or wrong |

LibreOffice ran in the container of Gotenberg 8.38, with its usual settings.

GridCraft drops the results of an array formula except the first one, because its own calculation fills them again. So Depaper reads the cells a second time, with the same library, and puts these results back. Four tables of Apache POI have more text since then, together 1,003 characters.

## The twelve types

Measured with invented files that LibreOffice 26.8 wrote, about 700 to 1,100 words each for texts and tables, on a machine with 6 processors that did other work too. The times are the median of five runs of a process of its own. "Lost" counts the words of the file that the PDF does not have.

| Type | Library | Time, memory | Pages (LibreOffice) | Lost words | State |
| --- | --- | --- | --- | --- | --- |
| `docx` | WordCraft | 0.03 s, 46 MB | 3 (3) | 0 of 1,119 | good enough |
| `doc` | WordCraft | 0.04 s, 44 MB | 3 (3) | 0 of 1,119 | the text misses comments |
| `odt` | WordCraft | 0.03 s, 47 MB | 3 (4) | 0 of 1,119 | good enough |
| `rtf` | WordCraft | 0.04 s, 45 MB | 4 (4) | 0 of 1,119 | pictures and metadata were missing. See [the RTF files](#rtf-files) for today. |
| `xlsx` | GridCraft | 0.04 s, 36 MB | 6 (5) | 2 of 708, at the edge of the page as in LibreOffice | good enough |
| `xls` | GridCraft | 0.02 s, 35 MB | 6 (5) | 4 of 708 | header, footer, paper size, comments and charts were missing. See [the tables](#tables) for today. |
| `ods` | GridCraft | 0.03 s, 34 MB | 7 (5) | 374 of 708 | formats and widths were missing. An own reader takes its place, see [below](#opendocument-tables). |
| `pptx`, `ppsx` | DeckCraft | 0.13 s, 98 MB | 3 (3) | 0 of 89 | notes in plain text boxes are missing |
| `ppt` | DeckCraft | 0.14 s, 100 MB | 3 (3) | 0 of 89 | date fields and some line breaks are missing |
| `odp`, `odg` | own reader, DeckCraft | 0.17 s, 104 MB and 0.14 s, 109 MB | 3 (3), 2 (2) | 0 of 59, 0 of 45 | good enough, see [below](#opendocument-presentations-and-drawings) |

### Real files

The public test files of [Apache POI](https://github.com/apache/poi) (Apache-2.0, commit `1a32ee59`) are 1,309 files that people sent because a program had trouble with them. They were used for measuring and are not in this repository. Each file had 1 GB of memory and 60 seconds. In the trial for #278 the type came from the end of the name, so the table shows what the libraries can do.

| Type | PDF made | Refused with a reason | With a password | Stopped at a limit |
| --- | --- | --- | --- | --- |
| `docx` | 114 | 15 | 2 | 0 |
| `doc` | 150 | 7 | 3 | 0 |
| `pptx`, `ppsx` | 86 | 11 | 0 | 0 |
| `ppt` | 119 | 22 | 5 | 1 (memory) |
| `xlsx` | 334 | 16 | 3 | 1 (time) |
| `xls` | 394 | 21 | 4 | 0 |
| `ods` | 1 | 0 | 0 | 0 |

The file that stopped at the time limit is `poc-shared-strings.xlsx`. It did not finish in 120 seconds either.

With #116, all files went the way of an import: `file` and the look into the parts found the type, then the converter ran. `file` has no clear answer for 58 of them. 23 of these are good files, for example `table-indent.docx`, `InlineStrings.xlsx` and `46904.xls`, and six need a password. After the look, the same 1,198 files became a PDF as with the type from the name, and 12 files keep an unknown type, all of them damaged.

So 1,198 of the 1,309 files became a PDF. These are the other 111, and what a person reads for them once the type is right:

| Files | What they are | Text |
| --- | --- | --- |
| 71 | damaged on purpose by a program that searches for crashes | "Depaper cannot read this office file", with one of the eight reasons |
| 16 | with a password, and no damage | "the office file needs a password" |
| 14 | from before Office 97: 7 `xls`, 4 `doc`, 3 `ppt` | "the office file is from a version of Office before 97, which Depaper does not read; save it in a newer format, for example DOCX, XLSX or PPTX, and import it again" |
| 6 | others that LibreOffice does not read either: cut off, or not valid | "Depaper cannot read this office file", with the reason |
| 4 | others that LibreOffice reads: an `xls` with an incomplete record, a presentation without a slide, a table nested more than 257 times, and a presentation of 91 pages that needs more than 1 GB (imported now, see [below](#own-page-output-for-presentations)) | the reason, or the name of the limit |

LibreOffice reads the 14 old files. Most `doc` files of Word 6 and 95 are read here too, only those in the letters of East Asia are not.

No file crashed the converter. `strace` showed no start of another program, no connection to a network and no file other than fonts and the file itself.

LibreOffice made PDFs of the same files. At least 99% of its words are in the PDF of Depaper for 93 of 99 `docx`, 114 of 131 `doc`, 47 of 65 `pptx` and 84 of 103 `ppt` files. Most of the others have charts and tables that DeckCraft draws as pictures, or deleted text of tracked changes that LibreOffice shows. The real losses are in [the issues](#what-is-missing).

### Tables

The words of the 334 converted `xlsx` files were read from their XML and looked for in the text and on the pages:

| Part | Files with it | What is lost |
| --- | --- | --- |
| Cells | 238 | One file loses its words. It is from a beta version of Excel 2007, with a format that no later version has. It has the general line. |
| Comments | 25 | nothing. The text has the words and the names of the authors. |
| Text boxes | 11 | They are on the pages. The search does not find some of their words in all 11 files, which have a line. |
| Charts | 9 | They are on the pages. The search does not find some of their words in 5 files, which have a line. |
| Headers and footers | 31 | nothing |

242 of the 334 files have no line at all. Two have pictures in WMF or EMF, which GridCraft cannot draw, and these have a line. 320 have a date of creation.

The 419 `xls` files were compared with the text of Tika 3.3.1 and with the PDFs of Gotenberg 8.38, the two services that v3.6.3 uses:

| `xls` files | Number |
| --- | --- |
| became a PDF | 392 |
| refused: damaged | 14 |
| refused: from before Excel 97 | 9 |
| refused: with a password | 4 |
| without any line | 218 of 392 |
| with words of Tika that Depaper has nowhere, and without a line | 0 |
| the same size of paper as with Gotenberg | 388 of 392 |
| the same number of pages as with Gotenberg | 302 of 392, and 341 with a difference of at most one page or 10% |

The third row from the end leaves out what is no word of the document: the codes of headers (`&L`, `&P`), the values behind a rounded number or a date, and the readings of Japanese words. A program also looked for words on the first 15 pages of each file that no person can see, for example black letters on a black box, and that Gotenberg shows. It found some in 14 files. The edge of a page or of a cell cuts them off, one or two letters earlier than in LibreOffice, or the file gives letters and cell nearly the same color.

A number that is wider than its column is `####` on the page, as in Excel, and the text has the number. These are the numbers of such cells in the files that LibreOffice reads too:

| Files | Before | With the width of the real digit | LibreOffice |
| --- | --- | --- | --- |
| `xlsx` | 1,203 | 103 | 90 |
| `xls` | 1,757 | 708 | 678 |

One difference remains: a date with the name of a month in another language has the English name ([#350](https://github.com/stokaro/depaper/issues/350)).

For `xlsx`, the PDF has at least 99% of the words of 197 of 247 files. The largest losses are pages after the limit of 2,000, which the report names. Many small ones are words that the edge of a cell cuts at another letter than in LibreOffice.

### RTF files

681 files went through the converter: 635 public test files of LibreOffice (MPL-2.0, commit `3522c0c1`), 44 of Apache Tika (Apache-2.0, commit `67c71c1e`), and two own ones. They were used for measuring and are not in this repository. Most of them are small, and show one thing that a program did wrong. About 70 of them come from Microsoft Word. LibreOffice has 40 more, which it keeps in a changed form because virus scanners complain about them. Both programs only read noise there, and they are not counted.

| `rtf` files | Number |
| --- | --- |
| became a PDF | 681 of 681 |
| without any line | 580 of 681 |
| with a line about something that is lost or can be wrong | 68 of 681 |
| the same number of pages as with Gotenberg | 635 of 665, and 656 with a difference of at most one page or 10% |
| the same size of paper as with Gotenberg | 648 of 665 |
| without a lost word of the pages of Gotenberg | 586 of 665 |

Gotenberg made no PDF of 16 files. The other 79 of the last row were looked at one by one. 16 are damaged on purpose, and both programs show other noise. In 9 files about lists, somebody changed the kind of the numbers by hand, and not the numbers that the file saves as text. Depaper shows the saved ones. In most of the others, the words are there in another form: a formula in one line, a list with another sign, a tab stop without its dots, a word divided at another place. Some have a line, for example for deleted text, or for a field that LibreOffice calculates. A few lists without saved numbers have a missing or wrong one, with a line ([#359](https://github.com/stokaro/depaper/issues/359)).

The words of Tika 3.3.1 were compared too. Apart from the damaged files, Depaper does not have the names that Tika gives to pictures (`file_0.png`), the entries for an index, the words of embedded files, and pairs of words that Tika joins where a note begins.

The slowest file needs 0.8 seconds, and half of the files less than 0.05 seconds.

### What is missing

The issues are in the order of their use:

| Issue | Types | Where the change belongs |
| --- | --- | --- |
| [#295](https://github.com/stokaro/depaper/issues/295) comments, date fields and notes | `doc`, `ppt`, notes of all slides | WordCraft, DeckCraft |
| [#350](https://github.com/stokaro/depaper/issues/350) words of text boxes and charts, names of months | `xlsx` | GridCraft |
| [#348](https://github.com/stokaro/depaper/issues/348) charts, drawings and colors on the pages | `xls` | Depaper |
| [#349](https://github.com/stokaro/depaper/issues/349) Excel 5 and 95 | `xls` | craft-libs |
| [#359](https://github.com/stokaro/depaper/issues/359) tables in tables, formulas, drawn lines, old pictures | `rtf` | craft-libs, WordCraft |
| [#355](https://github.com/stokaro/depaper/issues/355) inserted documents, SVG pictures, 3D and other rare things | `odp`, `odg` | Depaper, DeckCraft |
| [#381](https://github.com/stokaro/depaper/issues/381) words with their own letters in a cell, free forms, form fields and other rare parts | `ods` | Depaper, GridCraft |
| [#330](https://github.com/stokaro/depaper/issues/330) results of formulas that the file does not have | `xlsx` | Depaper, and GridCraft for wrong results |
| [#339](https://github.com/stokaro/depaper/issues/339) each shared crate once | all | Depaper, and a wish to ArtCraft |

Nobody has asked the ArtCraft project yet. Each contribution needs a yes of the owner first.

## Text from embedded files

For [#360](https://github.com/stokaro/depaper/issues/360), Depaper reads the words of an attached file inside the conversion worker. The worker first finishes the outer pages and compares the text with them. It then appends the name and text of each supported attachment. This keeps words that only appear inside the attachment out of the comparison of the outer pages. The original, page count and creation date still belong to the outer file.

- In Office Open XML packages the reader starts at the main document and follows internal relationships. An object needs a reference in the current XML. In Word this includes `w:objectEmbed` inside `w:object` as well as an OLE object. The reader skips deleted runs, removed slides, stale master and layout links, and links to external files.
- In Rich Text, the reader takes native data from [embedded objects](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-oleds/3395d95d-97f0-49ff-b792-28d331f254f1). It skips objects in deleted text and never opens a path from a Package label. When an older label has no code page, the reader accepts UTF-8 and otherwise uses Windows-1252.
- ArcForge reads ZIP parts and compound streams. A compound file has no checksum for a stream. ArcForge checks the allocation chains. The adapter selects a known root stream by ID in a new private folder, then checks the result, type and length. It never writes a document using an attachment name.
- The worker shares its time and memory limits across the whole conversion. It allows up to three levels, 128 embedded files, 64 MiB per extracted part and 256 MiB in total for the extra reads. The total includes relationship and source XML that the reader inspects, intermediate wrappers and the declared sizes of nested archive entries. The content of the outer document and all the added words share the 64 MiB text limit.

The tests import an invented Excel workbook in a letter, a presentation and a Rich Text file. Search finds the parent by the words of cells. Other cases check a nested letter, plain text, a PDF, unused and deleted objects and an unsupported type. The older comparisons below describe their original runs.

## OpenDocument presentations and drawings

Issues: [#299](https://github.com/stokaro/depaper/issues/299), [#300](https://github.com/stokaro/depaper/issues/300). A page of a talk and a page of a drawing have the same elements in OpenDocument, so one reader serves both. It is the crate [`uturis-odf-pages`](https://github.com/stokaro/uturis/tree/main/crates/odf-pages). It fills the model of DeckCraft, and DeckCraft draws the pages. It was written from the standard, OpenDocument 1.3. LibreOffice was only used as a program: small drawings that we made show how it reads what the standard leaves open. Its source was not read.

| Way | Result |
| --- | --- |
| The reader for `odp` in the open pull request 524 of DeckCraft and the ones after it | not used. It reads the usual talk without a lost word. It reads no drawing, and formulas, rare shapes and objects disappear without a sign. Its model for this has no place, so most of it would be new. The idea to turn an inserted chart into a chart of DeckCraft comes from there. |
| `xxun-odp`, DiaCraft | not used, see [the table above](#decision) |
| An own reader | used |

What it reads:

- Text with all levels of lists, links, fields, columns, and the styles of the page, the master page and the template. Letters without a color are black or white, after the ground below them.
- Frames, boxes, circles, polygons, paths, lines, connectors with their arrows, measures, groups, layers, and custom shapes with their formulas.
- Text that is bent into a form, which LibreOffice calls Fontwork. Five of these forms are drawn as the form of DeckCraft that looks the same. Another form becomes straight lines, with a line in the report.
- Tables with their templates, pictures, charts, backgrounds, gradients, patterns, transparency and shadows.
- Notes, comments and hidden slides. They are only in the text, as for `pptx`. The same is true for an object or a layer that the author hid or that only the screen or only the printer shows, where LibreOffice leaves it out of its PDF, and for a hidden text or paragraph. The report names the words, or counts an object without words.
- Numbers of lists with the words around them, in the scripts that LibreOffice offers. A number in a script that the reader does not know has the digits 1, 2, 3, and the report has a line.

A PDF of DeckCraft has pages of one size. A drawing can have others, so the converter makes one PDF for each run of pages with the same size, and PDFium joins them. The result goes through the same checks as every other PDF. Such a file has its fonts once for each run, and no links from one page to another. Links to an address stay.

What is not on the pages has a line: 3D scenes, the depth of a shape, form fields and videos, pictures in a format that DeckCraft does not read (SVG and PDF), other amounts of red, green, blue or gamma in a picture, a chart whose numbers stand in another file, a shape without a readable outline, and the end of a page over 5 m. An inserted letter or table is drawn again if its picture has the format of LibreOffice, which no library here reads. It is simpler then, and only the first sheet is on the page, so it has a line too. The text has all words of it. A formula is one line of text without fractions and roots, and has a line too.

A chart must not say something wrong. So the reader has [a list](https://github.com/stokaro/uturis/tree/main/crates/odf-pages/src/chart/known.rs) of what is drawn: the kinds of series, which of them can stand together, and each property with its values. We made 189 small charts with LibreOffice, and compared the pages one by one. A chart with anything that is not in the list is not drawn. The page has its picture from the file, or nothing, with a line, and the text has its names and numbers. LibreOffice saves this picture as a StarView metafile, which Depaper cannot read, so the place stays empty for its files. These charts are not drawn today:

- bubbles, several rings, surfaces, and a circle with a part in a second circle or with a negative value
- lines with steps, lines that lie, points in the order of their x values, and nets on each other or with a missing value
- columns of a hundred percent with lines over them, and a chart with everything on the second axis
- stock charts with the volume, with an axis that goes the other way, or with a day that has only some of its prices
- stacked areas with a part that has no color and others on it
- columns with a stack on the second axis, if a part of it is pale or has no color. The columns of the first axis stand behind it.
- a chart with more or fewer names than points
- points whose numbers on the x axis DeckCraft would write wrong: years, small steps such as 0.02, and dates

DeckCraft draws some charts in another way than LibreOffice, so [the reader](https://github.com/stokaro/uturis/tree/main/crates/odf-pages/src/chart/values.rs) changes their form. It adds up the values of stacked columns, lines and areas for each axis, and calculates the shares of a hundred percent. DeckCraft draws each part of a stack from zero. So a part without a color, for example in a waterfall or a Gantt chart, gets the color of the ground, and hides the grid there. LibreOffice does not write its usual colors, so the reader knows them: a chart is white, and the part behind its values is gray. The words of a chart have one color in DeckCraft. It is the one of the words at its axes. The numbers in stacked columns are series of their own that have no line in the legend. A line with a missing value becomes two lines, and points without a line become a line each. The fixed end of an axis is left out if a point would stand behind it. On a logarithmic axis, the smallest column gets a height, so the axis can begin one step lower. Of a circle with several series, only the first one is on the page. LibreOffice does the same. If the names under an axis have no space, some of them are only in the text.

A chart is drawn and has a line if a part of it is missing or simpler: a label of a single point, with words, or at a point or an area; a bar for errors; the line of a mean value; a trend line that DeckCraft cannot calculate as LibreOffice does, and the equation of one over dates; the numbers of stacked columns if the axis ends before one of them; the table of the values below it; a drawing on top; a picture as a color; days without the same time between them; an axis for values that goes the other way; a second axis for columns that lie; a hidden part of a stack if the file does not say what color is behind it; or symbols without a line in a net, with a trend line, or if there are more than 500. A chart with depth is drawn flat, without a line. [#355](https://github.com/stokaro/depaper/issues/355) has the list.

Depaper calculates no field and no cell. It shows the result that the file has: its text, or its value if there is no text. A field with neither is empty, and has a line. A date that changes every day often has no text in the file. It gets the day of the last save, because the author saw that one.

A picture, a chart or an inserted table never changes its form by accident. If the file leaves out the width or the height, the picture itself says the other one.

Nothing read these files here before, so the reader has limits of its own below the 1 GB and the 5 minutes of the child process:

| Part | Limit | Behind it |
| --- | --- | --- |
| XML of one part | 1,500,000 elements, 3,000,000 attributes, 256 levels | the rest is not read, with a line |
| Objects on one page and on all pages, with those that a master page repeats | 40,000 and 150,000 | only in the text, with a line. An object of a master page is left out. DeckCraft itself draws 100,000 shapes on a page and is silent about the others. |
| Formulas of a custom shape | 2,000 with 10,000 letters each, 256 levels deep | the formula has no value, with a line after the first 2,000 |
| Outline of a custom shape | 100,000 words | the rest is not drawn, with a line |
| Table | 100,000 cells, 1,000 columns, 500 copies of a row | left out, with a line |
| Inserted table | 200 rows, 100 columns | only in the text, with a line |
| Chart | 200,000 cells, 500 series | left out, with a line |
| Inserted objects | 100 MB of XML together, also if frames name the same one | the picture from the file, or nothing, with a line |
| Columns or parts of a circle in a chart | 20,000 | only in the text, with a line |
| Numbers in the stacked columns of a chart | 500 | only in the text, with a line |
| Levels of lists, of styles | 10, 64 | the last level counts |
| Side of a page | 5.08 m | cut, with a line |

Each formula is calculated once. One that names itself has no value, a division by zero gives 0, and a value that is no number never gets into a path. 43 invented files with one trap each and 800 files with random changes end only their own call. A picture, an object or a program that a file names outside of itself is never opened.

Measured with the 422 public test files of LibreOffice, the ODF Toolkit and Apache Tika that have one of the two formats. They are not in this repository. LibreOffice 26.8 of Gotenberg 8.38 made the pages to compare with.

| | `odp` | `odg` |
| --- | --- | --- |
| Files, with 3 templates | 358 | 64 |
| Became a PDF | 356 | 63 |
| Refused with a reason, because they are damaged on purpose | 2 | 1 |
| Compared with the PDF of LibreOffice | 343 | 64 |
| Another number of pages | 0 | 0 |
| Another size of the page | 2: one names the size 0, and for the other one LibreOffice takes the size of a hidden page | 1, which is longer than 5 m |
| Words of LibreOffice that are missing without a line | 0 | 0 |
| Files with a line about something that is missing or simpler on a page | 54 | 6 |

"Without a line" leaves out what is no loss: the date of today and the path of the file, which LibreOffice writes into fields, and the numbers of axes and most numbers of lists, which are drawn but have no text in the PDF. The slowest file has 1,000 pages and needs about two minutes. It is a test of the ODF Toolkit for speed.

These differences from LibreOffice are visible:

| Part | LibreOffice | Depaper |
| --- | --- | --- |
| Bullets of a list | as large as the font has them | a little smaller |
| Lines of a text | | can end one word earlier or later, because the widths of some fonts differ |
| A field for the date of today, or for the name of the file | the day of the conversion, the path of a temporary copy | what the author saw at the last save |
| A cell of a table with a value and no text | empty | the value |
| A picture without a width or a height in the file | a thin line | with the ratio of the picture |
| Charts | | the axes can end at another number, the grid is lighter, labels stand at other places, and the parts of a circle or a net go round the other way. Their words cannot be selected in the PDF, as for `pptx`. |
| An inserted letter or table with a picture that only LibreOffice reads | its picture | the text, or the used cells of the first sheet |
| A formula | with fractions and roots | one line of text |
| 3D | drawn | missing, or only the front |
| A text that is stretched to its box | wider or higher letters | letters as large as the box allows, in their usual form |
| An object without any style | in the green of LibreOffice | without a color |
| A picture that is not in the file, but has a color as a second choice | the color | nothing, with a line |
| An object on a layer that only the settings of the program hide | missing | on the page |
| A part of a text that the file calls hidden (`text:hidden-text`) | on the page | only in the text, with a line |

## OpenDocument tables

Issue: [#298](https://github.com/stokaro/depaper/issues/298). An own reader, [`uturis-odf-sheets`](https://github.com/stokaro/uturis/tree/main/crates/odf-sheets), reads the file into the workbook of GridCraft, and the [own page output for tables](#own-page-output-for-tables) draws the pages. It was written from the standard, OpenDocument 1.3. LibreOffice was only used as a program: small tables that we made show how it reads what the standard leaves open. Its source was not read.

The other way was the reader in the open pull request 4046 of craft-libs. It was read, and none of its code is here.

What pull request 4046 does well: it keeps the text that each cell shows, the names of all styles, the styles themselves, notes, drawings, joined cells, printed ranges and rules for colors. It has limits for hostile files, and it does not repeat empty cells in the memory.

The reasons for the own reader:

- It would replace only a part of the code, by estimate a fifth. The pull request gives names and trees. It does not interpret fonts, colors, forms of numbers, sizes, the setup of the page, headers, drawings and charts, and it does not fill the workbook of GridCraft.
- It refuses a file with a mistake in its XML. The own reader keeps what stands before the mistake, and the report has a line. Nothing may be lost without a line.
- It is not merged. Depaper depends on no fork of a stranger.

If it becomes a part of craft-libs, a change to it is a question for later.

What it reads:

- Values with the text that the author saw. This text is on the page, also if GridCraft would write the number in another way. A cell without a text, or with an empty one, gets a text from its value and its form. A form can hide a value, for example a zero. Then the page shows nothing, as in LibreOffice.
- Fonts, colors, lines, joined cells, turned and wrapped text, widths of columns, heights of rows, and colors that depend on values.
- Paper, margins, direction, headers and footers with their fields, printed ranges, rows and columns that repeat, page breaks, and a sheet that is made smaller to fit on a number of pages. Any size of paper works. A field for the day in a header has the day in the file. If there is none, it is the day of the import, as in LibreOffice, and a time without a saved one is left out.
- Pictures with their cut and their turn, simple shapes with their text, and charts. A chart is the picture that DeckCraft draws, under the same rules as in [a presentation](#opendocument-presentations-and-drawings). Its addresses name the cells of any sheet, or the copy of the numbers inside of the chart. Both work. Names on several levels, for example a year and a quarter, become one name for each point ("2023 Q1").
- The reading of Japanese words that Excel keeps beside them (`text:ruby-text`). It is only in the text, as LibreOffice does not show it on the page.
- Comments, hidden sheets, and hidden rows and columns. They are only in the text, with a line, as for `xlsx`.

LibreOffice decides which cells are on a page, and the reader does the same: it leaves out a page without a value, a line and a drawing, prints up to 83 empty rows and 29 empty columns that have the same ground or lines, and shows a sheet that the author did not want on paper only if no other one is printed.

Depaper calculates nothing. A formula without a result in the file has an empty cell and a line. LibreOffice 26.8 writes an empty text in the same way as a missing result: `=IF(1;"";"x")` has a formula and an empty paragraph, and no type. 16 of the public tables below have such cells only for this reason. So a cell with an empty paragraph has a line only if its formula cannot give a text: it calculates or compares at its outermost level, or it is a function such as `SUM` or `COUNT`. A program leaves out all results or none. So if one cell of a file certainly has no result, the uncertain ones count too, for example `=[.A1]`.

A result can have an empty text beside its number. LibreOffice 4.2 and 4.3 wrote many results in this way, and 27 of the public tables have such cells. Every version also writes a zero or `FALSE` like this if `VLOOKUP` or a matrix found an empty cell, and LibreOffice shows nothing there. One cell does not tell the two cases apart, but the file does: if another result than zero has an empty text and its form does not hide it, the program left out the texts, and the zeros are on the page too. In the other files, a zero with an empty text stays empty. This rule has a price: if all results without a text in a file of LibreOffice 4.2 are zeros, they are missing on the page, without a line. None of the public tables is such a file.

A value that the reader cannot read, for example `1,5` or a date without hyphens, is only in the text, with a line, if the cell has no text of its own.

A date before March 1900 and a time below zero have another meaning in Excel, and GridCraft writes them as Excel does. If the file has no text for such a cell, the page shows the value as the file writes it, for example `1899-12-31`.

What is not on the pages has a line too: form fields, drawings that are more than a simple shape, inserted documents, the small charts that fill a cell (sparklines), a chart that nobody here can draw right, pictures in a header, a color rule that the reader cannot read, and older values of changed cells. The text has their words, but not the older values.

The limits below the 1 GB and the 5 minutes of the child process:

| Part | Limit | Behind it |
| --- | --- | --- |
| Cells with a value | 1,000,000 | left out, with the number of them in a line |
| Letters of one cell or drawing | 100,000 | only in the text, with a line |
| Parts of the sheets with empty cells that have the same ground and lines | 1,000,000 | without them, with a line |
| Sheets | 1,000 | left out, with a line |
| Pages | 2,000, as for `xlsx` | only in the text, with a line |
| Rows and columns with a size of their own | 2,000,000 | have the usual size |
| Drawings | 20,000 | only in the text, with a line |
| Charts | 1,000 in a file. Together they look at 3,000,000 cells and hidden rows, each one at 400,000 cells, and one series at 200,000. | the picture from the file, or only the text, with a line |
| Points of all charts | 40 million. Many charts are less sharp than a few, down to 54 points for each inch. | only the text, with a line |
| Pictures of one PDF | a picture gets at most a 16th of the room that is left | the later pictures are coarser |

50 invented tables with one trap each went through the converter: a bomb, all cells of a sheet with a value, 200,000 columns with lines, a text of 60 million letters, a chart that names itself, 19,000 charts, a paper of 1 mm, and others. All of them end only their own call. One reaches the time limit: 5,000 frames with a picture of 20 million points, because the page output reads the picture again for each frame. The next ones are 300 styles with 50 color rules each over 30,000 cells (155 seconds) and 19,000 charts (75 seconds). The most memory is 970 MB, for 900,000 rows that must fit on three pages.

16 more have a trap in a chart: 1,000 frames that name the same chart, a chart with 300,000 elements, one series over all columns, one over 300,000 hidden rows in 1,000 charts, and others. The slowest needs 88 seconds, for 1,000 charts with 20,000 columns each. Two do not become a PDF, because the memory is not enough: a title of 10 MB in 1,000 frames, and 900,000 hidden rows with a value in each, also without a chart. GridCraft collects the look of hidden cells too.

A part of an open file can have a password of its own, for example its macros. Such a file is imported, because nobody here reads the macros.

Measured with the 1,131 public test tables of LibreOffice, the ODF Toolkit, PhpSpreadsheet, OpenSpout, readODS, pandas, calamine and eight smaller projects. 98 of them were written by Microsoft Office, others by OpenOffice, Lotus, KOffice, Gnumeric and `odfpy`. They are not in this repository. LibreOffice 26.8 of Gotenberg 8.38 made the pages to compare with.

| | Files |
| --- | --- |
| Became a PDF | 1,118 |
| Refused with a reason: 4 with a password, 8 that are empty or damaged, and 1 with 490 MB of XML | 13 |
| Compared with the PDF of LibreOffice | 1,104 |
| The same number of pages | 1,031 |
| At most a tenth or one page more or fewer | 47 |
| Further away | 26 |
| Another size of the page | 2 |
| Files without any line about something that is missing or simpler | 859 |

The files that are further away have charts or comments that are not drawn, more than 2,000 pages, a very large joined cell, headers that LibreOffice repeats on more pages, words that it breaks, or results that it calculates again.

In 167 of the compared files without a line, a word of the pages of LibreOffice is nowhere here. The words are the numbers of axes, which are drawn but have no text in the PDF, results that LibreOffice calculates again, such as `RAND()` and `TODAY()`, names of days and months in the language of the program, the day of the conversion in a header, the name of its temporary copy of the file, the header that it adds to a file without styles, and cut words of two cells that run together in the text of its PDF. The slowest file needs 10 seconds.

These differences from LibreOffice are visible:

| Part | LibreOffice | Depaper |
| --- | --- | --- |
| Rows that are as high as their text | the height is calculated again | the height in the file. So a page can end one row earlier or later. |
| Results of formulas, names of days and months, `TRUE` | calculated again, in the language of the program | the text that the file has |
| A cell with words in different letters, for example one bold word | each word with its own | all with the letters of the cell |
| A text with several lines in a cell that does not wrap | goes on over the empty cells beside it | as wide as its column |
| A text that is repeated until its cell is full | repeated | once |
| Charts | | as in [a presentation](#opendocument-presentations-and-drawings), and without a frame around them |
| A drawing with a pale ground over the cells | the cells can be seen through it | without a ground, with a line |
| A connection with corners, a free form | as in the file | a straight line, or a box, with a line |
| The day and the time in a header | of the conversion | the saved ones |
| A joined cell over 149 columns and 213 rows, in one file | on 22 pages | on all 110 pages |
| A file without styles for its pages | a header with the name of the sheet, and a footer | neither |

## Compared with paperless-ngx v3.6.3

26 files of the twelve types went through both: invented ones that LibreOffice, `python-docx`, `openpyxl` and `python-pptx` wrote, and files of Word, PowerPoint and OpenOffice from the public tests of [Apache Tika](https://github.com/apache/tika) (Apache-2.0). v3.6.3 ran with Tika 3.3.1 and Gotenberg 8.38. 17 of the 21 files that Depaper imports have the same number of pages. These differences are visible:

| Part | v3.6.3 | Depaper |
| --- | --- | --- |
| Date field | the day of the import | the day that the author saw |
| Tracked changes | deleted words are on the pages and in the text, in color | the document as it is after all changes, with a line about the deleted text |
| Content control in `docx` | its words are missing on the page | they are there |
| Title of the file, names of pictures (`image1.png`), alternative texts, marks such as `footnoteref` | in the text | not in the text. The title is in the metadata. |
| Notes of a presentation in a plain text box | in the text | missing, with a line ([#295](https://github.com/stokaro/depaper/issues/295)) |
| Table or chart inside of a presentation or a letter | the text has the cells too | the cells were missing in this run. See [text from embedded files](#text-from-embedded-files) for current behavior. |
| Table without a size of paper | A4 | Letter, as the format says. `ledger.xlsx` has 7 pages in place of 5. |
| Date in a table with the name of a month in German | `2. Februar 2024` | `2. February 2024` on the page. The text has the English name in both. |
| Table with a text that is longer than the page, `table.xlsx` | 5 pages, one of them with only the header and the footer | 6 pages, two of them with only the header and the footer |
| Text box in `odt` | with color and frame | the text without them, and `letter.odt` has 3 pages in place of 4 |
| Numbers of chapters in one old `odt` with 56 pages | begin with 1 | begin with 2, and 60 pages |
| Chart in a presentation | sharp at any size, words can be found on the page | a picture. The text has the words. |

14 tables in `ods` came later: the invented one, a copy that LibreOffice wrote, and 12 from public tests, by LibreOffice, Excel, `odfpy` and others. v3.6.3 refused one of them, which has no styles. Depaper imports all. The other 13 have the same size of the page in both, and 12 of them the same number of pages. The last one is the table with the very large joined cell. The day of creation is the same for all 13. Next to the differences from LibreOffice [above](#opendocument-tables), these are visible:

| Part | v3.6.3 | Depaper |
| --- | --- | --- |
| Result of a formula | calculated again. The invented table says 4711, and the page has 2. | the result in the file |
| Comment that the file shows all the time | on the page and in the text | only in the text, with a line |
| Header that no sheet uses, with `???` for its fields | in the text | not in the text |
| Names of the sheets | not in the text | in the text |
| Title of the file | in the text | in the metadata |
| Text box without a style | as large as its text | as large as the file says |
| File whose part `mimetype` is not the first one | refused | imported |

## The measure

A page never looks exactly as in Word, and LibreOffice does not either. The tests in [`crates/processing/tests/engines/office.rs`](../../crates/processing/tests/engines/office.rs) ask for what a reader needs:

1. All words of the file are in the text: comments, notes, headers, footers, footnotes and hidden sheets too.
2. All shown words are in the PDF, and in the archive file made from it.
3. Something is drawn at the place of each word. A PDF can have a word in its text that nobody sees.
4. The file contains all its fonts.
5. The numbers of pages and pictures are right.
6. No page of the archive file had to become a picture.

For a comparison with LibreOffice, two more numbers help: the share of words on the same page, and the median distance of the first letters. For the letter in `docx` they are 100% and 2.2 points, for the talk in `pptx` 100% and 2.7 points, and for the table in `xlsx` 90% and 14 points. They are not a part of the tests, because LibreOffice is not Word.

A conventional single-disk office ZIP can have up to 1 MiB of padding after its end record. Depaper verifies the directory boundary, checks the resulting private copy with ArcForge, and gives that copy to the readers for recognition, properties and conversion. The original stays byte-for-byte as uploaded. An ambiguous boundary refuses the file.

### Comparing the move to Uturis

The public set for [Uturis #8](https://github.com/stokaro/uturis/issues/8) is the 343 regular files under `/test/resources/` in [Apache Tika 67c71c1e](https://github.com/apache/tika/tree/67c71c1e8724d951ff2190a8f5e9940fcb825a0b) with these extensions, ignoring case.

| Group | Files |
| --- | --- |
| Text | 85 DOCX, 54 DOC, 17 ODT, 44 RTF |
| Tables | 37 XLSX, 34 XLS, 4 ODS |
| Slides and drawings | 30 PPTX, 1 PPSX, 23 PPT, 4 ODP, 1 ODG |
| Mail | 9 EML |

Keep the files outside the repository. Use a fresh process for each file and a separate empty output folder per run. Give the same bytes and lowercase extension to the `convert` example of depaper-office at 5ce43e0 and to the one here. Use the same fonts, time zone and wall clock (2026-01-20 12:00:00 UTC). Leave monotonic time running. WordCraft can record the current time. Compare the exit status and SHA-256 of every output file, including extra PDF pages of mail, without rewriting the outputs. Record timeouts separately.

For `testWORD_null_style.docx`, WordCraft can draw the file but ArcForge cannot supply all the XML for a second reading. Keep the PDF and report `NotCompared`. The same holds for a part with a wrong checksum. An unreadable Word header, footer or style part also counts as a damaged part. A password request still stops the read.

## Files made to break the converter

26 invented files have one trap each: a bomb, entities that grow, an external picture, a field that starts a program, deep nesting, a cell at the last row, a formula of itself, and others. All of them end only their own call, within the limits for time and memory, and no secret of another file gets into the result. Another test changes the invented files at random. 2,000 of them were converted for this record: 1,784 became a PDF, the others were refused with a reason, and none crashed.

The libraries unpack ZIP containers themselves, with the crate `craft-zip`. Everything else that reads or writes archives in Depaper uses ArcForge. Here it stays as it is: the readers of all three programs work on the packages of `craft-zip`, so ArcForge would need a change in each of them, and a file inside an office file never leaves the child process. The way to ArcForge is a small interface for "give me this part" in craft-libs. It would be a contribution to that project.

## Own page output for tables

GridCraft names the standard fonts of PDF and does not put them into the file. Letters of many languages are lost, and such a page cannot go into an archive file. Three ways were compared:

| Way | Foreign code to maintain | Own code | Result |
| --- | --- | --- | --- |
| Change `gridcraft-pdf` with a patch | about 1,000 changed lines in a crate of 4,000 | none | not built |
| `office2pdf` in place of GridCraft | none, but 257,000 lines and 297 more packages | none | 0 lost words in the tables |
| **Own crate with the name and the functions of `gridcraft-pdf`** | none | 1,080 lines | all fonts in the file, 2 and 0 lost words |

The third way is [`crates/sheet-pdf`](https://github.com/stokaro/uturis/tree/main/crates/sheet-pdf). GridCraft still decides what is on which page and where. The crate finds fonts and forms with the code of WordCraft and writes the file with `krilla`, as WordCraft and DeckCraft do. If GridCraft needs another function one day, the build fails and names it.

## Own page output for presentations

`deckcraft-pdf` draws two pictures of each slide, and all of them can wait in the memory until they are compressed. A presentation of 70 slides with one photo behind them needed 2 GB and got refused, and its PDF had 222 MB.

[`crates/slide-pdf`](https://github.com/stokaro/uturis/tree/main/crates/slide-pdf) takes the place of that crate, for all formats that DeckCraft draws. DeckCraft still says where each shape and each letter stands.

| Part of a slide | In the PDF |
| --- | --- |
| text in one color, with its lines and marks | text |
| shapes in one color, whole lines, plain backgrounds | forms |
| photos in the format JPEG | the same photo, once for all slides. A path cuts it if it has round corners or another form |
| the shadow, the glow and the reflection of a photo | a picture behind the photo, with only what stands out. A border that is half transparent is in it too |
| other pictures with no more points than the page shows | the same points, once |
| gradients, patterns, shadows of other shapes, soft edges and other effects, dashed lines, arrows, tables, charts, formulas, drawings in the formats WMF and EMF, large PNG pictures, and photos with less than one point for two points of the page | a picture that DeckCraft draws, with hidden text |

The first five rows are a list of what is known to look the same. Everything else stays a picture, so a new kind of shape in DeckCraft needs no change here. Such a picture has 200 points for each inch, or 300 if it can have words in it, so a table or a chart gets unclear only when somebody zooms in far. It has the shapes that follow each other from the back to the front without a plain one between them, and it ends where nothing more is drawn. If they are photos in other colors, without words and without a transparent part, it is a JPEG with a quality of 90. A photo that has a soft edge or an opacity and other colors is stored without loss, because `krilla` has no way to give a JPEG a transparent part. If a slide needs more than 8 pictures, or if colors mix with what is behind them, the whole slide is one.

Parts of the crate go back to DeckCraft, with the MIT License in [`licenses/deckcraft-MIT.txt`](../../licenses/deckcraft-MIT.txt): `links.rs` and `text.rs` to its crate `deckcraft-pdf`, and the rules for borders, groups and cut photos in `plain.rs` to `deckcraft-render`. `text.rs` and `draw.rs` also use the proposal of zest.hogun, pull request 2595 of DeckCraft, which writes text and forms in place of pictures.

- Not more than 64 MB of pictures wait until they are compressed. Of the photos that another slide could have too, the converter keeps at most 16 MB. One that comes back later gets the same bytes again, and `krilla` stores the same bytes once.
- What somebody cut away from a photo is not in the PDF, and neither is what is outside of its form, for example its corners or the hole of a ring. A free form that crosses itself, for example a star that is drawn in one line, has such a hole too. DeckCraft fills it if the photo is a picture of the slide. The standard, ECMA-376, shows both the ring and the frame with an open middle, so here the PDF is not the same as DeckCraft's picture. PowerPoint was not tried. A ring with a shadow is still drawn by DeckCraft, with a filled hole. The rest of a photo in the format JPEG is compressed again, with at most 300 points for each inch. If it keeps its points, it gets the quality of the file and not a better one, which would only make it larger. The place where a photo was taken, and other notes of the camera, are not there either.
- What is behind something opaque is not there either, because every program can take the photos out of a PDF file, and a share link can give only the archive file away. `cover.rs` goes through each slide from the front to the back and keeps which points of the page are covered completely. A shape of any form counts, and so do the opaque points of a picture. A long line counts in pieces that overlap, so that the work does not grow with its square (`strokes.rs`). The work has a limit in steps and not in seconds, so each computer gets the same file, and the report has a line when it is reached (`edges.rs`). A line with corners that DeckCraft fills in another way than a viewer has its outline in the file, if a photo is behind it. The covered points of a photo get the color of those beside them, and the photo is compressed again. A photo that nobody sees is left out. Photos of the master and the layout keep what is behind a shape of a slide, so that they are only once in the file. The words behind a shape stay in the text, as in every other format.
- DeckCraft gets a picture of one point in the color of the photo when it draws a shadow or a glow, and a small copy for a reflection, so that it does not keep all photos in the memory.
- A font whose maker does not allow to put it into other files is drawn as forms, with hidden text in a free font.
- A test compares the pages with those that DeckCraft draws, point by point, and looks at the largest group of points that differ. The mean of a page would hide a small part that is missing.

Measured with invented files on a busy computer with 3 processors, so the times are rough:

| File | Before | Now |
| --- | --- | --- |
| 200 slides with one photo behind all | 5,422 MB of memory, 217 s, PDF of 630 MB | 47 MB, 0.4 s, 0.4 MB |
| 200 slides that each have the same photo of 1920 x 1080 points, with other boxes in front of it | refused | 455 MB, PDF of 86 MB |
| 120 slides that each have the same photo of 12 million points, with other boxes in front of it | refused | 847 MB, 243 MB |
| 200 slides, each with another photo | 5,766 MB, 379 s, 637 MB | 432 MB, 2.7 s, 52 MB |
| 50 slides, each with another photo in shades of gray | 1,600 MB, 76 s, 78 MB | 685 MB, 11 s, 19 MB |
| 200 slides, each with another photo of 2,000 x 1,500 points with round corners and a shadow, 131 MB of photos together | refused | 760 MB, 167 MB |
| The same as `.odp` | refused | below 1 GB, 150 MB |
| 25 slides with a photo and a pen that goes over a part of it 160 times | 9.9 s, and the part was still in the file | 3.1 s |
| One slide with 40 forms of 290 lines that cross each other | 100 s | 7 s |
| 200 slides, each with 8 cards with a gradient and a shadow, and plain shapes between them | 17 s of processor time, PDF of 27 MB | 46 s, 47 MB |

What a box covers must not be in the file, so a photo with other boxes in front of it is stored once for each slide. 200 slides with the photo of 12 million points are still refused. With the same box on 200 slides it is stored once, and the PDF has 2 MB. A photo of the master or the layout is always stored once.

210 presentations of Apache POI became a PDF, with 1,469 pages. 545 pages have no picture that DeckCraft draws, and 40 are such a picture as a whole. The largest of these files needs 477 MB. 1,450 pages have no difference to the pictures of DeckCraft that the comparison sees. On the other 19, an edge of a letter, a photo or a colored area is less than one point of 100 for each inch beside its place. All 210 PDF files became valid PDF/A-2 files.

## The HTML part of a mail

#117 needs a library that draws the HTML of a mail without a browser and without a network. The five candidates got the same preparation as Depaper will do: no scripts, forms and frames, no address of a server or a file, and the old attributes for colors and sizes as CSS.

They drew the HTML parts of 165 real mails, the group "hard ham" of the public collection of [SpamAssassin](https://spamassassin.apache.org/old/publiccorpus/). These are mostly newsletters with tables in tables. The files are not in this repository. Chromium drew the same files as the measure: 136,813 words on 413 pages.

| Library | Words that no page has | Mails with 99% of the words | Pages | Fonts not in the file | Time, memory at most | License |
| --- | --- | --- | --- | --- | --- | --- |
| **WordCraft**, with columns that follow their content | 0.23% | 160 | 412 | 0 | 0.07 s, 30 MB | in the program with #116 |
| WordCraft as it is | 2.04% | 93 | 779 | 0 | 0.07 s, 30 MB | the same |
| [`sghtmltopdf`](https://crates.io/crates/sghtmltopdf) | 0.57% | 139 | 476 | 0 | 0.05 s | three packages under MPL-2.0 |
| [`ironpress`](https://crates.io/crates/ironpress), one mail over the time | 6.23% | 27 | 606 | 2,132 | 6.57 s, 32 MB | packages under MPL-2.0 |
| [`fullbleed`](https://crates.io/crates/fullbleed) 2.5.61 | 20.45% | 78 | 408 | 354 | 1.78 s, 53 MB | MIT |
| [`fulgur`](https://crates.io/crates/fulgur) | 25.85% | 14 | 870 | 0 | | packages under MPL-2.0 |

Decided: WordCraft.

- It loses the fewest words. The largest loss is 44 of 1,363 words in one mail. WordCraft as it is gives all columns of a table the same width, and then words break in the narrow ones. About ten lines in Depaper take these widths away before the layout, and WordCraft sizes the columns by their content. They also set A4 and the small margins of #117.
- It adds no package.
- `strace` ran over the unchanged mails. 161 of them have pictures on a server and 63 have scripts. WordCraft opened no connection and no file except fonts and the mail.
- `fullbleed` opened no connection either, but it takes the address of a picture as the name of a file and tries to open it. So a mail could name a file of the server.
- Pages look simpler than in a browser: some widths, colors behind text and frames are different.

### How Depaper uses it

The mail reader in Uturis reads the mail, and the child process for office files runs it with the same limits.

- **`mail-parser` reads the mail.** It is under the MIT License or the Apache License 2.0. It opens each part, also the ones of a mail inside a mail, and it decodes the names and the subject. Depaper decodes the texts itself, because many mails name a wrong charset or none, and because no library here reads `iso-2022-kr`, `iso-2022-cn` and `hz-gb-2312`.
- **Depaper writes new HTML, and cuts nothing out of the old one.** The tokenizer of `craft-html` reads the HTML. For each element and attribute in a fixed list, Depaper writes a new one and escapes its value. The words of all other elements stay. A mistake in this list leaves out something for the eye. The other way, a list of what to remove, would let through what nobody thought of.
- **No address of the mail gets to the drawing.** A picture gets a number as its new address, and WordCraft asks Depaper for this number. It is one of the parts of the mail, in a format with pixels. The address of a link is only text in the PDF.
- **The header and the HTML are two documents.** So the styles of the mail cannot change the header. PDFium joins the pages, as for presentations.
- **The words are compared.** What the new HTML has and no page shows is a line in `missing`.
- **A cell with `rowspan` can be longer than its page.** WordCraft does not divide it, and the rest would stand below the paper. Depaper sees this in the layout, puts the whole cell into its first row, and draws the pages again.

Two choices differ from paperless-ngx v3.6.3, seen from outside with 71 invented mails:

- A mail without a date gets the day of the import. The reference gives 1900-01-01.
- Texts with a wrong charset keep their letters. In the reference, `Köln` becomes `Kln` if the mail names UTF-8 and has the letters of Windows.

Mails with traps in the HTML are a part of the tests: scripts, frames, pictures and style sheets on a server, names of files as addresses, and HTML that is damaged, nested 30,000 times or many megabytes long. Such a mail is imported, not refused, as long as it stays within the limits for time and memory. The unit tests also cut these mails into pieces, join them 20,000 times, and read each result by strict rules of their own.

## HEIC pictures

The public image leaves this decoder out because of patents on HEVC, see the [duties for whoever publishes the image](document-engines.md#licenses-and-duties). Everything here is about builds that contain it.

Issue: [#304](https://github.com/stokaro/depaper/issues/304). Depaper read these pictures with `heif-oxide` 0.4.0 and its decoder `rust_h265` 0.5.0. The comments of `rust_h265` say that parts are ported from FFmpeg, which is under the LGPL. [`xtask/origins.md`](../../xtask/origins.md) has the places. `craft-heif` with the decoder `heic-rs` 0.1.4 takes its place. Neither has such a comment, `heic-rs` says that it was written from the specification, and both forbid `unsafe`. The decoder was also compared with the sources of FFmpeg, libde265 and HM, the reference program of the standard. `origins.md` has the result.

Compared with the pictures of libheif:

| | Before | Now |
| --- | --- | --- |
| Same pixels, of 63 test files of Nokia | 41 | 38 |
| Refused, and libheif reads it | 4 | 7 |
| Time for all 63 files | 0.8 s | 1.2 s |
| 12 megapixels in 48 tiles, several threads | 0.14 s, 112 MB | 0.15 s, 156 MB |
| the same with one thread, in the child process | 0.55 s | 1.0 s |
| 48 megapixels in 192 tiles, several threads | 0.72 s, 437 MB | 0.73 s, 567 MB |
| the same with one thread, in the child process | 2.4 s | 4.5 s |

A preview runs with one thread. `heif-oxide` used more threads than Depaper gave it, and `heic-rs` keeps to the number. The time of the processor is nearly the same.

The three files less have several layers for 3D pictures. The reason names that and asks for another format. A picture of 48 megapixels goes through the whole import with the limit of 1 GB. Depaper now also uses the color profile in the file, which phones write for their wide colors.

The test files of Nokia have only one of the three forms in which HEIC stores colors. 120 invented pictures of each form were compared with those of libheif too:

| Form | Who writes it | Before | Now |
| --- | --- | --- | --- |
| 4:2:0, one color for four pixels | phones | 93 right, 27 with colors that differ more | all right |
| 4:2:2, one color for two pixels | some cameras of Canon and Sony | refused | refused |
| 4:4:4, a color for each pixel | programs, when somebody asks for full colors or for no loss | all right | 39 right, 81 refused, none wrong |

So pictures with full colors are a loss. `heic-rs` 0.1.4 also has a wrong table for 4:2:2, and reads a part of these pictures with wrong colors and without an error. Depaper asks for the form first and refuses 4:2:2 before anything is decoded.

`heic-rs` 0.1.5 repairs both forms, but `craft-heif` asks for exactly 0.1.4, also in its newest commit. With only this number changed in a private copy, all pictures of the three forms were right. [#311](https://github.com/stokaro/depaper/issues/311) is the issue for it.

`heic-rs` 0.1.5 and 0.2.0 were also tried without `craft-heif`. They mirror pictures around the wrong axis, which makes 4 of the 8 orientations wrong. Depaper would also need its own limits for hostile files, which `craft-heif` has. So `craft-heif` stays.

## Page operations

`organize` of PdfCraft (commit `fa0281a6`) and qpdf 12.2.0 did the same five things with each file: copy, rotate, reverse the pages, take the first page, and merge. Each call had 1 GB and 20 seconds.

| Files | `organize` | qpdf |
| --- | --- | --- |
| 65 PDF files of this repository | all done, 0.3 s for one operation with all files | all done, 0.6 to 1.0 s |
| 1,017 test files of qpdf and PDFium | 926 to 945 done, the others refused | 912 to 931 done, the others refused |
| 112 hostile files | no crash, 0.3 s | no crash, 8 to 29 s, one file reached the time limit twice |

Decided: qpdf stays for #92, #93 and #217. `organize` is fast and stable, but it loses content without a word:

- Fields of a form that a reader has to draw first (`NeedAppearances`) are empty afterward. 32 files had another text than before, 27 of them for this reason.
- Attached files, bookmarks or fields were lost when the pages were reversed (54 files).
- Pages that a file names twice are there only once: 2 of 4 in one file.
- One damaged file came out with 0 readable pages of 5, and no error. qpdf repairs it.

It is worth another look when it keeps these parts and reports what it cannot keep. The engine would then also work inside a browser.

qpdf has a loss of its own: a merge with `--empty --pages` drops the bookmarks and attached files of the sources (7 of the 65 files, 113 of the 1,017). So #93 begins with the first file and adds the attached files of the others with `--copy-attachments-from`. The bookmarks of the others are missing, and the result of the task names these documents.

## Work in the browser

This is for the time after phase 1. Measured with the web version 0.23.2 of PdfCraft and the content security policy of Depaper (`crates/http/src/web.rs`):

- **Size:** 117 MB, 37 MB with gzip and 26 MB with Brotli. Text recognition is 15 MB more. The interface of Depaper loads 0.2 MB to start.
- **Policy:** its own start page does not run with the policy. With another start page it runs, needs no exception, and asks no other server.
- **Keyboard and screen reader:** everything is drawn on one canvas. A screen reader gets one empty text field, and the key Tab never leaves the canvas.
- **Phone:** at a width of 390 pixels, its side panels cover the page.
- **Languages:** German appears by itself.

Decided: Depaper does not use the web version, because people with a screen reader or only a keyboard could not use it.

The engine without the interface (`organize`, `annot`, `forms` and `redact`) has 5.8 MB as WebAssembly, 2.1 MB with gzip. It can work behind controls of Depaper on top of PDF.js, or on the server in a child process. Compare it with the editor of PDF.js first, which Depaper already ships. `annot`, `forms` and `redact` have no license problem, and one `unsafe` line. `sign` needs a release candidate of the crate `rsa`.

Each kind of work has an issue for later: notes and marks ([#305](https://github.com/stokaro/depaper/issues/305)), forms ([#306](https://github.com/stokaro/depaper/issues/306)), signatures ([#307](https://github.com/stokaro/depaper/issues/307)), and blacking out ([#308](https://github.com/stokaro/depaper/issues/308)).

## Changes to foreign code

Uturis supplies the sheet and slide writers, fallback font and the versions of krilla and pdf-writer that the writers use. The Depaper workspace needs no Office patches. The remaining SQLx patch is unrelated.

## Following the source

Use one Uturis commit for the adapter, pictures and slide tests. [Uturis records the upstream revisions and licenses](https://github.com/stokaro/uturis/blob/main/ORIGINS.md). Repeat the measurements when changing them. Check the licenses with `cargo deny check`.

## Size, build and image

| | Before | With office files |
| --- | --- | --- |
| `depaper-processing`, amd64, not stripped | 17.6 MB | 92.7 MB: 49 MB machine code, 11 MB fixed data with 7 MB of fonts, and symbols |
| the same on Alpine Linux (musl), arm64 | not measured | 85.8 MB, in an earlier state of this change |
| packages in `Cargo.lock` | 608 | 809 |

Removing the symbols and optimizing across crates (`lto = "thin"`) makes the program on Alpine Linux 64.6 MB, and the build takes 27 minutes in place of 10. Depaper does not do that now. [#339](https://github.com/stokaro/depaper/issues/339) looks for a way that costs less.

- The build on Alpine Linux needs no other C library and no fontconfig. The three invented files were converted there with an empty environment, with all words and all fonts.
- The libraries look for fonts in `/usr/share/fonts`, `/usr/local/share/fonts` and the font folders of the user. The image has Liberation, Droid Sans Fallback, Carlito and Caladea in `/usr/local/share/fonts`, and nothing else is needed.
- Carlito and Caladea have the widths of Calibri and Cambria, the usual fonts of Office since 2007, so lines and pages end at the same places. They add 3.1 MB. WordCraft and DeckCraft ask for them by name, and `crates/sheet-pdf` does it for tables. Without them, Liberation Sans and Serif take their place. PDF files, scans and texts do not use them, because Depaper asks for the files of Liberation and Droid Sans Fallback by their names there. The 78 test documents gave the same texts, positions of words and pictures of pages with the two fonts and without them. A logo in the format SVG can use every installed font, so also these.
- The first build takes 10 minutes longer on 3 processors.
- A build with an empty cache downloads the four repositories of ArtCraft, 0.9 GB. That takes about 70 seconds longer, for each package of the workspace, because Cargo reads the description of each package in `Cargo.lock`.

## Licenses

All crates are under "MIT or Apache-2.0" or another license that `deny.toml` had before. New:

| Part | License | Duty |
| --- | --- | --- |
| `jpeg-encoder` | (MIT or Apache-2.0) and IJG | This software is based in part on the work of the Independent JPEG Group. This sentence must stay in the documentation. |
| Source Sans 3, Inter, Source Serif 4, JetBrains Mono, built in by WordCraft | OFL-1.1 | The license text goes with the program. The fonts are not sold alone. |
| Liberation Serif, built in by `crates/last-font` | OFL-1.1 | the same, and Depaper has the text already |
| Carlito and Caladea, files from the Debian packages `fonts-crosextra-carlito` and `fonts-crosextra-caladea` | OFL-1.1 | The license texts are in the folder of the licenses of the image. |

There is no font under the Ubuntu license, and no code under a copyleft license. The names of licenses alone do not show that, so the comments of all packages were searched for programs under a copyleft license. [`xtask/origins.md`](../../xtask/origins.md) has the result, and `cargo xtask licenses` repeats the search for the packages of the program. `cargo xtask licenses` collects the texts for the image. It now also reads the fonts of ArtCraft, and it has the texts of two projects that leave them out of their packages.

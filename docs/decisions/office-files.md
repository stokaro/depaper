# Office files, mail and work on pages: the ArtCraft libraries

Issue: [#278](https://github.com/stokaro/depaper/issues/278). Date: 2026-12-24.

Approval: the owner decided on 2026-12-24 that the ArtCraft libraries take the place of Tika and Gotenberg for office files, and that missing parts are added there or in a fork. The owner also asked on that day to work through the backlog. All other points follow the recommendation of the issue and the measurements below, and the owner gives feedback after a test of the whole result.

[ArtCraft](https://github.com/storytold) is a family of document programs in Rust under "MIT or Apache-2.0": WordCraft, GridCraft, DeckCraft and PdfCraft, with common crates in craft-libs.

## Decision

| Work | Part | Decision |
| --- | --- | --- |
| Word and OpenDocument texts, RTF | WordCraft | use now |
| Excel and OpenDocument tables | GridCraft, with an own page output | use now |
| PowerPoint | DeckCraft | use now |
| OpenDocument presentations and drawings | nothing is good enough | refused until a reader exists ([#299](https://github.com/stokaro/depaper/issues/299), [#300](https://github.com/stokaro/depaper/issues/300)) |
| The HTML part of a mail (#117) | WordCraft | use with #117, see [mail](#the-html-part-of-a-mail) |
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

The import still refuses all office files. The conversion works behind the boundary, and #116 connects it to the import type by type.

### The boundary

The converter is the crate [`depaper-office`](../../crates/office). It gets the content of a file and its type, and returns the text, the metadata, the PDF and a list of what it left out. It knows nothing about the database, the settings or the server, and no other crate of Depaper names a library of ArtCraft. `depaper-processing` is the only user. It starts the converter in a child process with limits, like every engine, see [the record about engines](document-engines.md). `Processing::office` is the entrance.

The libraries are behind the feature `office` of `depaper-processing`, which is off. The program does not grow, and the other checks do not build them. `cargo xtask check --office` turns it on, and one job of CI runs that. #116 turns it on for the program. The first build of the libraries takes 4 to 7 minutes in each job of CI that has no cache.

The PDF of the converter then goes through `Processing::process` like the PDF of a user. So the archive file, the checks of each page and the report are the same.

### Files that are not complete

A file whose text is lost without a report must not enter the archive as if it were complete. So:

- A type that is not good enough is refused with a reason.
- `missing` has one line for each part that the converter left out: a picture that cannot be read, a letter without a font, pages after the limit. WordCraft names 256 letters and 256 pictures and gives the number of the others, and after 1,000 lines Depaper does the same.
- The text of a file has a limit of 64 MB, and a file above it is refused. A value of the metadata is cut after 10,000 bytes, and `missing` says so.
- The import of #116 also compares the words of the text with the words on the pages, and names those that no page has.

One loss has no report yet: WordCraft reads text boxes that stand inside each other only to the fourth level, and draws tables inside each other only to the ninth. The words of the table are still in the text, so the comparison finds them. Those of the text box are not. [#295](https://github.com/stokaro/depaper/issues/295) has this case.

## The twelve types

Measured with invented files that LibreOffice 26.8 wrote, about 700 to 1,100 words each for texts and tables, on a machine with 6 processors that did other work too. The times are the median of five runs of a process of its own. "Lost" counts the words of the file that the PDF does not have.

| Type | Library | Time, memory | Pages (LibreOffice) | Lost words | State |
| --- | --- | --- | --- | --- | --- |
| `docx` | WordCraft | 0.03 s, 46 MB | 3 (3) | 0 of 1,119 | good enough |
| `doc` | WordCraft | 0.04 s, 44 MB | 3 (3) | 0 of 1,119 | the text misses comments |
| `odt` | WordCraft | 0.03 s, 47 MB | 3 (4) | 0 of 1,119 | good enough |
| `rtf` | WordCraft | 0.04 s, 45 MB | 4 (4) | 0 of 1,119 | pictures and metadata are missing |
| `xlsx` | GridCraft | 0.04 s, 36 MB | 6 (5) | 2 of 708, at the edge of the page as in LibreOffice | dates are missing |
| `xls` | GridCraft | 0.02 s, 35 MB | 6 (5) | 4 of 708 | header, footer, paper size, comments, charts and metadata are missing |
| `ods` | GridCraft | 0.03 s, 34 MB | 7 (5) | 374 of 708 | formats, widths and metadata are missing |
| `pptx`, `ppsx` | DeckCraft | 0.13 s, 98 MB | 3 (3) | 0 of 89 | notes in plain text boxes are missing |
| `ppt` | DeckCraft | 0.14 s, 100 MB | 3 (3) | 0 of 89 | metadata, date fields and some line breaks are missing |
| `odp` | none | | | | refused |
| `odg` | none | | | | refused |

### Real files

The public test files of [Apache POI](https://github.com/apache/poi) (Apache-2.0, commit `1a32ee59`) are 1,309 files that people sent because a program had trouble with them. They were used for measuring and are not in this repository. Each file had 1 GB of memory and 60 seconds. The type came from the end of the name, so the table shows what the libraries can do.

| Type | PDF made | Refused with a reason | With a password | Stopped at a limit |
| --- | --- | --- | --- | --- |
| `docx` | 114 | 15 | 2 | 0 |
| `doc` | 150 | 7 | 3 | 0 |
| `pptx`, `ppsx` | 86 | 11 | 0 | 0 |
| `ppt` | 119 | 22 | 5 | 1 (memory) |
| `xlsx` | 334 | 16 | 3 | 1 (time) |
| `xls` | 394 | 21 | 4 | 0 |
| `ods` | 1 | 0 | 0 | 0 |

The file that stopped at the time limit is `poc-shared-strings.xlsx`. It did not finish in 120 seconds either. #116 gives office files a time limit of their own, because the usual one is 30 minutes.

An import finds the type from the content, with the program `file`, before the converter starts. For 58 of these files it gives no office type: 28 times `application/x-ole-storage`, 11 times `application/encrypted`, 11 times `application/octet-stream` and 8 times `application/zip`. Some of them are good files, for example `table-indent.docx`, `InlineStrings.xlsx` and `46904.xls`, and all five DOCX and XLSX files with a password get `application/encrypted`. DOC, XLS and PPT files with a password mostly keep their type. As it is now, the import would refuse them as an unsupported type: 23 files that the converter reads, and 6 with a password. #116 has to recognize them better.

So 1,198 of the 1,309 files became a PDF. These are the other 111, and what a person reads for them once the type is right:

| Files | What they are | Text |
| --- | --- | --- |
| 71 | damaged on purpose by a program that searches for crashes | "Depaper cannot read this office file", with the reason of the library |
| 16 | with a password, and no damage | "the office file needs a password" |
| 14 | from before Office 97: 7 `xls`, 4 `doc`, 3 `ppt` | "the office file is from a version of Office before 97, which Depaper does not read; save it in a newer format, for example DOCX, XLSX or PPTX, and import it again" |
| 6 | others that LibreOffice does not read either: cut off, or not valid | "Depaper cannot read this office file", with the reason |
| 4 | others that LibreOffice reads: an `xls` with an incomplete record, a presentation without a slide, a table nested more than 257 times, and a presentation of 91 pages that needs more than 1 GB | the reason, or the name of the limit |

LibreOffice reads the 14 old files. Most `doc` files of Word 6 and 95 are read here too, only those in the letters of East Asia are not.

No file crashed the converter. `strace` showed no start of another program, no connection to a network and no file other than fonts and the file itself.

LibreOffice made PDFs of the same files. At least 99% of its words are in the PDF of Depaper for 93 of 99 `docx`, 114 of 131 `doc`, 47 of 65 `pptx` and 84 of 103 `ppt` files. Most of the others have charts and tables that DeckCraft draws as pictures, or deleted text of tracked changes that LibreOffice shows. The real losses are in [the issues](#what-is-missing).

For tables, the PDF has at least 99% of the words of 197 of 247 `xlsx` and 189 of 305 `xls` files. The largest losses are pages after the limit of 2,000, which the report names, and header, footer, comments and charts of `xls` files. Many small ones are words that the edge of a cell cuts at another letter than in LibreOffice.

### What is missing

The issues are in the order of their use:

| Issue | Types | Where the change belongs |
| --- | --- | --- |
| [#116](https://github.com/stokaro/depaper/issues/116) | connects the import: first `docx`, `doc`, `odt`, `pptx`, `ppsx` and `ppt`, then `rtf`, `xlsx`, `xls` and `ods` when their issues below are closed | Depaper |
| [#295](https://github.com/stokaro/depaper/issues/295) comments, dates and notes | `doc`, `ppt`, notes of all slides | WordCraft, DeckCraft |
| [#297](https://github.com/stokaro/depaper/issues/297) dates, headers, comments, charts | `xlsx`, `xls` | GridCraft |
| [#296](https://github.com/stokaro/depaper/issues/296) pictures, lists, metadata | `rtf` | craft-libs, WordCraft |
| [#298](https://github.com/stokaro/depaper/issues/298) formats and widths | `ods` | GridCraft |
| [#299](https://github.com/stokaro/depaper/issues/299) a reader | `odp` | DeckCraft |
| [#300](https://github.com/stokaro/depaper/issues/300) a reader | `odg` | DeckCraft |
| [#301](https://github.com/stokaro/depaper/issues/301) each shared crate once | all | Depaper, and a wish to ArtCraft |

Nobody has asked the ArtCraft project yet. Each contribution needs a yes of the owner first.

## The measure

A page never looks exactly as in Word, and LibreOffice does not either. The tests in [`crates/processing/tests/engines/office.rs`](../../crates/processing/tests/engines/office.rs) ask for what a reader needs:

1. All words of the file are in the text: comments, notes, headers, footers, footnotes and hidden sheets too.
2. All shown words are in the PDF, and in the archive file made from it.
3. Something is drawn at the place of each word. A PDF can have a word in its text that nobody sees.
4. The file contains all its fonts.
5. The numbers of pages and pictures are right.
6. No page of the archive file had to become a picture.

For a comparison with LibreOffice, two more numbers help: the share of words on the same page, and the median distance of the first letters. For the letter in `docx` they are 100% and 2.2 points, for the talk in `pptx` 100% and 2.7 points, and for the table in `xlsx` 90% and 14 points. They are not a part of the tests, because LibreOffice is not Word.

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

The third way is [`crates/sheet-pdf`](../../crates/sheet-pdf). GridCraft still decides what is on which page and where. The crate finds fonts and forms with the code of WordCraft and writes the file with `krilla`, as WordCraft and DeckCraft do. If GridCraft needs another function one day, the build fails and names it.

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

Depaper still removes scripts, forms and addresses itself, and the drawing runs in a child process with limits. Mails with traps in the HTML were not made here. They are a part of the tests of #117.

## HEIC pictures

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

qpdf has a loss of its own: a merge with `--empty --pages` drops the bookmarks and attached files of the sources (7 of the 65 files, 113 of the 1,017). #93 has to add them, or name them before the merge.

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

There are none in the program. `[patch]` in [`Cargo.toml`](../../Cargo.toml) replaces three crates:

| Crate | Replaced by | Why | For the project? |
| --- | --- | --- | --- |
| `krilla` | the changed version in craft-libs | WordCraft and DeckCraft need it. A patch counts only in the file of the own workspace. | it is theirs |
| `gridcraft-pdf` | `crates/sheet-pdf`, 1,080 lines | fonts, see above | no. It would connect GridCraft to the fonts of WordCraft. The wish for fonts in the file is a fair one. |
| `epaint_default_fonts` | `crates/last-font`, 10 lines | DeckCraft builds in Ubuntu Light from it. Depaper does not accept the license of that font and gives Liberation Serif. | yes, a switch for the built-in font |

## Following the source

The three programs have releases about every two weeks, but their crates are not on crates.io, and craft-libs has no releases. `Cargo.toml` names one commit of each repository, and `deny.toml` allows these four sources and no other. The commits are from the main branches of 2026-12-23 and 2026-12-24.

- An update is a pull request that changes the commits and repeats the measurements. It takes the commit of a release if there is no reason for a newer one.
- `cargo deny check` reports known security problems of the packages below them.
- If the project stops, the commits stay usable, and Depaper can keep a copy: the licenses allow it. A copy of a repository needs a yes of the owner first.

WordCraft, GridCraft and DeckCraft each name another commit of craft-libs, so about 30 crates are in the program two or three times ([#301](https://github.com/stokaro/depaper/issues/301)).

## Size, build and image

| | Before | With the feature `office` |
| --- | --- | --- |
| `depaper-processing`, amd64, not stripped | 17.6 MB | 92.7 MB: 49 MB machine code, 11 MB fixed data with 7 MB of fonts, and symbols |
| the same on Alpine Linux (musl), arm64 | not measured | 85.8 MB, in an earlier state of this change |
| packages in `Cargo.lock` | 608 | 809 |

The program without the feature became 1 MB smaller with the other decoder for HEIC pictures: 16.6 MB on amd64.

Removing the symbols and optimizing across crates (`lto = "thin"`) makes the program on Alpine Linux 64.6 MB, and the build takes 27 minutes in place of 10. Depaper does not do that now. [#301](https://github.com/stokaro/depaper/issues/301) looks for a way that costs less.

- The build on Alpine Linux needs no other C library and no fontconfig. The three invented files were converted there with an empty environment, with all words and all fonts.
- The libraries look for fonts in `/usr/share/fonts`, `/usr/local/share/fonts` and the font folders of the user. The image has Liberation and Droid Sans Fallback in `/usr/local/share/fonts`, and nothing else is needed.
- The first build takes 10 minutes longer on 3 processors.
- A build with an empty cache downloads the four repositories of ArtCraft, 0.9 GB. That takes about 70 seconds longer, also without the feature `office`, because Cargo reads the description of each package in `Cargo.lock`.

## Licenses

All crates are under "MIT or Apache-2.0" or another license that `deny.toml` had before. New:

| Part | License | Duty |
| --- | --- | --- |
| `jpeg-encoder` | (MIT or Apache-2.0) and IJG | This software is based in part on the work of the Independent JPEG Group. This sentence must stay in the documentation. |
| Source Sans 3, Inter, Source Serif 4, JetBrains Mono, built in by WordCraft | OFL-1.1 | The license text goes with the program. The fonts are not sold alone. |
| Liberation Serif, built in by `crates/last-font` | OFL-1.1 | the same, and Depaper has the text already |

There is no font under the Ubuntu license, and no code under a copyleft license. The names of licenses alone do not show that, so the comments of all packages were searched for programs under a copyleft license. [`xtask/origins.md`](../../xtask/origins.md) has the result, and `cargo xtask licenses` repeats the search for the packages of the program. `cargo xtask licenses` collects the texts for the image. It now also reads the fonts of ArtCraft, and it has the texts of two projects that leave them out of their packages.


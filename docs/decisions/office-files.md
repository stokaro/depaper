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

The import still refuses all office files. The conversion works behind the boundary, and #116 connects it to the import type by type.

### The boundary

The converter is the crate [`depaper-office`](../../crates/office). It gets the content of a file and its type, and returns the text, the metadata, the PDF and a list of what it left out. It knows nothing about the database, the settings or the server, and no other crate of Depaper names a library of ArtCraft. `depaper-processing` is the only user. It starts the converter in a child process with limits, like every engine, see [the record about engines](document-engines.md). `Processing::office` is the entrance.

The PDF of the converter then goes through `Processing::process` like the PDF of a user. So the archive file, the checks of each page and the report are the same.

### Files that are not complete

A file whose text is lost without a report must not enter the archive as if it were complete. So:

- A type that is not good enough is refused with a reason.
- `missing` has one line for each part that the converter left out: a picture that cannot be read, a letter without a font, pages after the limit.
- The import of #116 also compares the words of the text with the words on the pages, and names those that no page has.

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

The public test files of [Apache POI](https://github.com/apache/poi) (Apache-2.0, commit `1a32ee59`) are 1,309 files that people sent because a program had trouble with them. They were used for measuring and are not in this repository. Each file had 1 GB of memory and 60 seconds.

| Type | PDF made | Refused with a reason | With a password | Stopped at a limit |
| --- | --- | --- | --- | --- |
| `docx` | 114 | 15 | 2 | 0 |
| `doc` | 149 | 8 | 3 | 0 |
| `pptx`, `ppsx` | 86 | 11 | 0 | 0 |
| `ppt` | 119 | 22 | 5 | 1 (memory) |
| `xlsx` | 334 | 16 | 3 | 1 (time) |
| `xls` | 394 | 22 | 3 | 0 |

No file crashed the converter. Most refused files are damaged on purpose, or older than Word 97 and Excel 97. `strace` showed no start of another program, no connection to a network and no file other than fonts and the file itself.

LibreOffice made PDFs of the same files. At least 99% of its words are in the PDF of Depaper for 93 of 99 `docx`, 114 of 131 `doc`, 47 of 65 `pptx` and 84 of 103 `ppt` files. Most of the others have charts and tables that DeckCraft draws as pictures, or deleted text of tracked changes that LibreOffice shows. The real losses are in [the issues](#what-is-missing).

For tables, the PDF has at least 99% of the words of 197 of 247 `xlsx` and 189 of 305 `xls` files. The largest losses are pages after the limit of 2,000, which the report names, and header, footer, comments and charts of `xls` files. Many small ones are words that the edge of a cell cuts at another letter than in LibreOffice.

### What is missing

The issues are in the order of their use:

| Issue | Types | Where the change belongs |
| --- | --- | --- |
| [#116](https://github.com/stokaro/depaper/issues/116) | connects the import, first with `docx`, `odt`, `pptx` and `ppsx` | Depaper |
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
| `office2pdf` in place of GridCraft | none, but 257,000 lines and 297 more packages | none | 0 lost words in the tables. It cuts words of the letter in two and loses 32 of 1,119. |
| **Own crate with the name and the functions of `gridcraft-pdf`** | none | 1,080 lines | all fonts in the file, 2 and 0 lost words |

The third way is [`crates/sheet-pdf`](../../crates/sheet-pdf). GridCraft still decides what is on which page and where. The crate finds fonts and forms with the code of WordCraft and writes the file with `krilla`, as WordCraft and DeckCraft do. If GridCraft needs another function one day, the build fails and names it.

## Changes to foreign code

There are none. `[patch]` in [`Cargo.toml`](../../Cargo.toml) replaces three crates:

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

| | Before | With the converter |
| --- | --- | --- |
| `depaper-processing`, amd64, not stripped | 17.6 MB | 95.6 MB: 51 MB machine code, 11 MB fixed data, 7 MB fonts, and symbols |
| the same on Alpine Linux (musl), arm64 | not measured | 85.8 MB |
| packages in `Cargo.lock` | 571 | 725 |

Removing the symbols and optimizing across crates (`lto = "thin"`) makes the program on Alpine Linux 64.6 MB, and the build takes 27 minutes in place of 10. Depaper does not do that now. [#301](https://github.com/stokaro/depaper/issues/301) looks for a way that costs less.

- The build on Alpine Linux needs no other C library and no fontconfig. The three invented files were converted there with an empty environment, with all words and all fonts.
- The libraries look for fonts in `/usr/share/fonts`, `/usr/local/share/fonts` and the font folders of the user. The image has Liberation and Droid Sans Fallback in `/usr/local/share/fonts`, and nothing else is needed.
- The first build takes 10 minutes longer on 3 processors.

## Licenses

All crates are under "MIT or Apache-2.0" or another license that `deny.toml` had before. New:

| Part | License | Duty |
| --- | --- | --- |
| `jpeg-encoder` | (MIT or Apache-2.0) and IJG | This software is based in part on the work of the Independent JPEG Group. This sentence must stay in the documentation. |
| Source Sans 3, Inter, Source Serif 4, JetBrains Mono, built in by WordCraft | OFL-1.1 | The license text goes with the program. The fonts are not sold alone. |
| Liberation Serif, built in by `crates/last-font` | OFL-1.1 | the same, and Depaper has the text already |

There is no font under the Ubuntu license, and no code under a copyleft license. `cargo xtask licenses` collects the texts for the image. It now also reads the fonts of ArtCraft, and it has the texts of two projects that leave them out of their packages.


# Engines for text recognition, PDF/A and PDF repair

Issue: [#41](https://github.com/stokaro/depaper/issues/41). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

The issue recommends option 4: Tesseract, qpdf and PDFium from the start, OCRmyPDF and Ghostscript as separate programs until Depaper's own PDF/A output passes an independent validator. This record leaves out the step with OCRmyPDF and Ghostscript, for two reasons. Both programs are copyleft, and the owner does not want programs under the GPL or the AGPL in the image, see [An image without the GPL](#an-image-without-the-gpl). And the own output passed the validator in the measurements below.

The decision came with a trial. The crate [`depaper-processing`](../../crates/processing) replaced it with #42 to #45, and this record has the numbers of the crate. The [import](../imports.md) calls it. The thumbnails came with #46.

## Decision

Depaper uses programs and libraries under permissive licenses, and writes the text layer and the PDF/A file itself.

| Work | Engine | How |
| --- | --- | --- |
| Text recognition, orientation of a page | Tesseract with Leptonica | started as a program |
| Repair, decryption, form values as page content | qpdf | started as a program |
| Page pictures, text and page size of a PDF | PDFium | loaded by a child process of Depaper that lives only for one task |
| Reading pictures, leveling, cleaning | Rust | in the same child process |
| Text layer, PDF/A file | Rust, with an own small reader and writer for the objects of a PDF | in the same child process |

The rules for child processes are in the [server architecture](server-architecture.md).

### The boundary

`depaper-processing` has one entrance for this work, the type `Processing`. The rest of Depaper does not know which engine is behind it. The file is only read in all calls.

| Call | In | Out | For |
| --- | --- | --- | --- |
| `identify` | file, name of the upload, whether the installation takes office files | the type of the content, and who processes it: the part for documents, for office files, for office files that Depaper cannot import yet, or for mail | #42, #35, #116 |
| `facts` | PDF | own text of each page, the mark "tagged", signed or not, protected or not | #43, #115 |
| `process` | file, kind, settings | the text, the number of pages, the archive file if the rules ask for one, and the report | #43, #44, #45, #114 |
| `office` | file, type | the text, the properties, a PDF that goes through `process` next, and what is missing in them, see [office-files.md](office-files.md) | #116 |
| `picture` | file, kind, page, largest width and height | the picture, upright and on white, as WebP | #46 |
| `languages`, `missing_languages` | | the languages with data, and those without | #43, #70 |

`process` makes the decisions of #43 and #44 itself: whether text recognition runs, which text counts, and whether there is an archive file. So the import, a new reading of a stored document and the tests all follow the same rules.

All calls block, so the server makes them on a thread for blocking work. One value of `Processing` serves the whole server, because its limits for simultaneous work hold for all calls together. A call can be canceled from another thread.

The calls wait in two queues. `process` has a number of places that depends on the machine (#182). A document takes one place for each page that it recognizes at the same time, and it never works on more pages than it has places, whatever `PAPERLESS_OCR_USER_ARGS` asks for. All other calls are short and do not wait for the text recognition of another document. The two calls that look at the type of a file have two places of their own, because a preview of a large picture can take some seconds.

The settings are: languages, output type, mode, cleaning, leveling, rotation and its threshold, color, last page for OCR, and resolution. All calls also have limits: for the time of one call (30 minutes for `process` and 5 minutes for the others, waiting does not count), for the memory of one process (1 GB) and for the size of a written file (4 GB).

Each call works in a private folder below `PAPERLESS_SCRATCH_DIR` and removes it at the end. The archive file stays until the import has moved it. A server that was killed leaves such folders behind. `remove_leftovers` removes them at the next start, but not the folders of another server that uses the same place: each one holds a lock on its folders while it lives.

The **report** says for each page what happened to it: kept, a picture and why, turned, leveled, cleaned. It also names each loss, see [What the archive file loses](#what-the-archive-file-loses). The caller writes it to the log. It never contains text of the document.

An **error** has a type, so that the caller can tell the person what to do:

| Error | Example |
| --- | --- |
| about the file | damaged and not to repair, an unsupported type or kind of picture, a page that PDF/A does not allow, over a limit |
| about the settings | a value that is not supported, a language without data |
| about the installation | a program is missing, was stopped by the system, needed too much memory or time, may not use a file, or the disk is full |

A picture of an unsupported kind is not a damaged one. The libraries tell the two apart, and the error does too: the person can save the picture in another format. Such kinds are TIFF files with rare compressions or colors, and JPEG files with 12 bits for each color.

The third kind says nothing about the file. An import must not call a file damaged because qpdf or Tesseract did not start. The exit code shows the difference: qpdf ends with 0, with 3 if it repaired something, and with 2 if it could not read the file. No exit code, or 126 and 127 from a shell, means that it did not run. Two exit codes do not say enough: qpdf also ends with 2 if the system refuses it a file, and Tesseract ends with 1 then, as for a page without readable text. There Depaper looks at the message.

A Linux system can have a security profile for each of these programs. The AppArmor profile of Ubuntu 26.04 lets qpdf open only files of the same user whose names end in `.pdf` or `.json`, below the home folders, `/tmp`, `/var/tmp`, `/mnt` and `/media`. The files of an upload have other names. So qpdf gets the original under the name `original.pdf`, as a hard link in a second private folder, where no program writes. If a link is not possible, it gets a copy in the first one. That is so if the temporary files are on another disk than the document, or if the document belongs to another user. The copy needs the space of the document until the end of the task. A stored file keeps its name, and qpdf gets a copy in the private folder only if it cannot open the file. With `PAPERLESS_SCRATCH_DIR` in another place, such a system needs a change of the profile, and the error says so.

A signed PDF, or one that needs a password, is not an error. It is stored with what can be read, without an archive file, and the report says why (#115).

If a process needs more than its limit of memory, or if the system stops it, the error is about the installation too. It names the program and the limit. Depaper does not know then whether the file or the limit is the reason. PDFium cannot continue after a failed request for memory: it keeps a lock, and each later call waits forever. So Depaper ends the process at the first failure.

A call that took too long says how much processor time it had, and whether it did nothing at the end. So a process that hangs can be told apart from one on a busy machine.

A full disk is named as such. The programs cannot write their messages then, so Depaper looks at the free space when one of them fails.

An exit code of 0 does not mean that the result is complete. On a full disk, qpdf 12.2.0 writes a part of the file and ends with 0 and no message. A viewer still opens such a file, with fewer pages or with empty ones. So Depaper looks at each new file of qpdf before anybody gets it. The last lines of a PDF say at which byte its table of objects begins. qpdf counts these bytes itself, also the ones that did not reach the disk, so the table is at another place if anything is missing. A change of pages also compares the number of pages. qpdf cannot answer the first question: it says nothing about a file without its last 7 bytes, and it has warnings about complete files that it made of some damaged ones. What a program prints goes to the memory and not to the disk, with a limit of 64 MB.

A drawing in a PDF can contain itself, or thousands of others. PDFium follows them until the memory is gone. If the process ends this way, Depaper cuts these drawings out of a copy and tries once more. The report says in how many places. The limits are 10,000 drawings on a page and a depth of 40.

### What happens to a page

Three rules, in this order:

1. **Kept.** The page stays as it is, with its fonts and vector graphics. A page without text gets an invisible text layer. All of these must be true:
   - Depaper knows every construct on the page and knows that PDF/A allows it. This is a list of known things, not a list of forbidden ones. It covers the operators in the content and also the entries of the page, of its pictures, forms, fonts and marks. An unknown entry is a reason for rule 2.
   - The whole content follows the grammar of PDF. Some libraries stop at the first error and give back what they read before it, and then the rest of the page is gone. This is the reason for the own reader.
   - PDFium draws the page before and after the conversion. No pixel differs visibly, and no word is lost. Depaper draws with 100 dpi and allows a difference of 32 of 255 for each color.
2. **Picture.** Otherwise the page becomes a picture with 300 dpi. PDFium draws it from the original file. Its own words, or the recognized ones, lie on it as invisible text. The report names the reason. If the picture would not have all letters, there is no archive file, see [Fonts that are not in the file](#fonts-that-are-not-in-the-file).
3. **Refused.** If PDF/A does not allow the page itself, because a side is shorter than 3 or longer than 14,400 points (about 5 m), there is no archive file. The import fails, as #44 says. The reason names the page and the two settings that let the file in: `PAPERLESS_OCR_OUTPUT_TYPE=pdf` and `PAPERLESS_ARCHIVE_FILE_GENERATION=never`.

The list and the comparison need each other. The comparison finds what the code does wrong with a construct that it claims to know. The list finds what PDFium does not show: PDFium ignores `UserUnit` and the default color spaces of a page, so both pictures are equally wrong. The validator finds neither. It accepted every wrong page that the review of this record found.

Depaper never marks a file as PDF/A if one of its pages did not pass rule 1 or 2. The original is only read and stays as it is.

With the default settings, a PDF with usable text gets no archive file at all (#44). So these rules matter for scans, for PDFs with both kinds of pages, and for `PAPERLESS_ARCHIVE_FILE_GENERATION=always`.

### Large pages

A picture for rule 2 or for the text recognition has at most 36 million pixels, and at most 32,000 on one side. A larger page gets a lower resolution, and the report names it. So a page up to A2 has 300 dpi, A1 has 215, A0 has 152, and a page of 2 x 2 m has 76. No process needed more than 257 MB for `odd-plan.pdf`, a page with 36 million pixels. Without the limit, an A0 plan needed 1.5 GB, and the page of 2 x 2 m failed.

This limit is about pages that Depaper draws. `PAPERLESS_OCR_MAX_IMAGE_PIXELS` is about pictures that come with a file (#45).

### What a kept page can have

A step that turns every page into a picture would pass the validator, but it would not be useful.

| | Fonts in the archive file | Other constructs |
| --- | --- | --- |
| Kept | TrueType with WinAnsiEncoding, with MacRomanEncoding, with own `Differences`, or as symbols without an encoding; TrueType and CFF for Identity-H (`CIDFontType2`, `CIDFontType0`); Type 1, Type 1C and Type 3 | paths, clipping, forms, marks with `ActualText`, transparency (not in PDF/A-1), shadings, gray, RGB and CMYK colors, color profiles, default color spaces, palettes, JPEG, CCITT and Flate pictures with masks, inline pictures, links, bookmarks, title and author |
| Becomes a picture | damaged fonts and absent fonts without a checked replacement, own `Differences` of a TrueType font in PDF/A-1, which forbids them | patterns, spot colors (`Separation`, `DeviceN`), JPEG 2000, overprint settings, halftones, layers that are switched off, soft masks in graphics settings |

There is a test file for each usual producer in `crates/test-documents`:

| Program | File | Fonts |
| --- | --- | --- |
| Chrome | `producer-chrome.pdf` | TrueType for Identity-H, Type 3 for signs and emoji |
| Chrome, Arabic and Hebrew | `producer-chrome-arabic.pdf`, `producer-chrome-hebrew.pdf` | TrueType for Identity-H, `ActualText` around single letters |
| macOS | `producer-macos.pdf` | TrueType with MacRomanEncoding |
| LibreOffice | `producer-libreoffice.pdf` | page 1 TrueType as symbols, page 2 Type 1 |
| pdfTeX | `producer-latex.pdf` | Type 1 with own `Differences` |
| XeTeX | `producer-xelatex.pdf` | CFF for Identity-H (`CIDFontType0`) |
| cairo | `producer-cairo.pdf` | page 1 TrueType, page 2 Type 1C |

Every page of these files stays as it is in PDF/A-2 and PDF/A-3. In PDF/A-1, the first page of `producer-chrome.pdf` becomes a picture, because Chrome draws its signs with transparency.

Microsoft Word was not available, so its files come from the public tests of other projects (Apache-2.0 and MIT). `tools/install-word-files.sh` downloads 14 of them for the tests: Word 2007, 2013, 2016, 2019 and Microsoft 365 on Windows, two files of Word on macOS and one of an online version, with a footer, tables, pictures, a link, text boxes, Japanese and Chinese letters, and one as PDF/A-3. Every page of them stays as it is in PDF/A-2 ([#234](https://github.com/stokaro/depaper/issues/234)).

Before [#274](https://github.com/stokaro/depaper/issues/274), a larger test covered 115 pages in 69 public files from Word. Depaper kept 63 pages. It drew 39 pages in 16 files as pictures because Arial or Times New Roman was missing. The other 13 pages belonged to two signed files and to files that another program changed or damaged. These counts describe the earlier conversion.

### Fonts that are not in the file

A PDF can name a font and not contain it. A viewer then takes a similar one. PDFium has the letters of Western Europe built in, and nothing else: in Russian, Polish, Greek or Japanese text the letters were missing or were boxes, and the review of #232 found such pages in archive files. Installed fonts alone did not help. PDFium takes one only if it has exactly the wanted name, or for Chinese, Japanese and Korean text with a public list of codes.

So Depaper answers the request of PDFium for a font itself, with fonts that every image can contain:

| Text | Font | License |
| --- | --- | --- |
| Latin, Greek, Cyrillic, Hebrew | Liberation Sans, Serif and Mono, in the style that the PDF asks for | OFL-1.1 |
| Chinese, Japanese | Droid Sans Fallback Full, which also has 6,580 rare signs that names of people and places have | Apache-2.0 |
| Korean | Droid Sans Fallback. The full one has no Korean syllables. | Apache-2.0 |

The widths come from the PDF, so each word stays in its place. The letters look different from the original font, as in every other viewer without this font.

For PDF/A-1, 2 and 3, Depaper can also embed the letters it used for the preview. This keeps text sharp when a Word PDF omits Arial, Times New Roman or Courier New. The report names both fonts. Only the archive copy changes.

- This applies to simple TrueType fonts with an exact Windows face name, a matching descriptor and WinAnsiEncoding. It covers regular, bold, italic and bold italic. The character map must agree with the encoding. Each glyph must be present and have the width the PDF gives it.
- Only the [checked files](../../crates/processing/src/job/archive_fonts.rs) of Liberation 2.1.5 from the Debian 13 package qualify. Another build with the same file name can still serve the preview. Depaper does not embed it.
- Pages share a font program. Depaper checks the smaller subset again and keeps the checked WinAnsi set if trimming fails. It compares the rendered page and the words with the input as for other kept pages. If the checks fail, the usual rules for a picture or a missing letter apply.

**Which letter is it?** Without the font, a code has a meaning only if the PDF or a public list gives it one. Before PDFium opens such a file, Depaper writes into its own copy what each code means:

- `Symbol` and `ZapfDingbats` belong to the 14 standard fonts, and the PDF standard lists their signs. PDFium has both fonts, but it finds them only by some spellings of the names. With `SymbolMT` as a TrueType font, "5 µg" became "5 mg" in the archive page and "5 g" in the text. Now all spellings lead to the same font, for example `SymbolMT`, `Symbol,Bold` or a name with the mark for a part of a font. The encoding in the PDF can put a sign at another code. A test compares the drawn signs with the ones of another font.
- For `Wingdings`, for fonts with signs of a company and for every other font with codes of its own, there is no public list. Their letters count as unknown, unless the PDF has a table with the meaning of its codes (`ToUnicode`).
- If two statements in the PDF contradict each other, Depaper makes no archive file. In a font with an encoding for single bytes, the text comes from the table. In a font with a public encoding or list for Chinese, Japanese or Korean, page and text follow the codes, as in other viewers and in the reference: with the codes of "1250" and a table that says "9874", the text is "1250". PDFium has these public lists, and Depaper reads them from it.
- Two spellings of the same letter are no contradiction, for example "ﬃ" and "ffi", or a wide space and a normal one. If a font has a table but no encoding, the usual letters for its codes are only a guess, and a guess contradicts nothing. LibreOffice writes such fonts.
- The name of a font tells whether it has signs instead of letters. Whole words count: `Lexicon` and `Headings` are fonts for text. If the encoding and the table agree on letters, they are letters, except for Wingdings, Webdings and Marlett, where both only name the key.
- A font for bar codes has a known text, but its replacement would show digits instead of bars. The text is stored, and there is no archive file.
- Old Chinese programs write the name of a font in GBK. The binding of PDFium does not ask for a replacement of a font with such a name, so the font gets a name in ASCII.

A letter without a known meaning is `�` in the text, and the report says how many there are. So nobody reads a wrong dose, and nobody takes the text for complete.

Two other cases have a limited answer when the PDF has no `ToUnicode` table.

- A TrueType symbol font can store its signs at U+F000 through U+F0FF. Depaper checks the embedded program and the font flags before reading the low byte. With no separate encoding, it uses the public lists for Symbol and Zapf Dingbats. Other private signs stay unknown. The PDF/A copy can receive the missing table without redrawing the page. The original keeps its bytes.
- Some missing Windows fonts use glyph numbers as codes. For horizontal `Identity-H` with the Adobe Identity collection, Depaper checks the full face name in the parent, descendant and descriptor. In 18 checked faces of Arial, Courier New, Times New Roman, Tahoma and Verdana, numbers 3 through 97 mean printable ASCII. The [list and checks](../../crates/processing/src/job/named_fonts.rs) exclude subsets, embedded programs and custom glyph maps. Even a partial text table takes precedence.

A graphics state can select a font that the viewer ignores. A painted tiling pattern can use a font with unknown signs. The report names the affected page and font in these cases. Depaper skips a picture that would give a misleading archive copy. A pattern chosen for strokes alone does not affect filled text.

Some missing fonts use a single sign for several letters, such as **ti**. When the replacement cannot draw the whole sign, the words remain searchable but there is no archive copy. This part of [#240](https://github.com/stokaro/depaper/issues/240) is still open.

PDFium also leaves some letters out of its text without a word, although it draws them: a single letter that only a second replacement font has, for example the "1" of "第1页". Depaper compares the text of PDFium with the operations of the page and puts such a letter back into its line. If the two do not agree, it reports the number of missing letters. A letter that is drawn twice at the same place, to make it bold or for a shadow, is in the text once.

**Is it in the replacement?** Then Depaper checks each visible letter: is it in the font that takes its place? Some fonts have one sign for several letters, such as "ti" or "ffi". PDFium has all of these letters in its text and draws only the first one, so such a sign counts as missing. Only "fi" and "fl" have a sign in the free fonts. If a letter is not in the font, or if nobody can know which letter a code means, then

- there is no archive file, also with `PAPERLESS_ARCHIVE_FILE_GENERATION=always`, because its picture would show less than the original. The import succeeds. The report names the page, the font and the number of letters.
- the own text of the PDF is stored if the PDF says what its letters are, because the recognition would read a picture without them.
- with `PAPERLESS_OCR_OUTPUT_TYPE=pdf` a page that stays as it is has all that the original has, so the file is made.

The check does not look for ink at the place of each letter, although this sounds simpler. A white letter, one below a picture and one outside of the visible area leave no ink and are not lost. A box or a wrong letter in place of an unknown one leaves ink and is a loss. The tests compare the ink of each word with the same page with embedded fonts.

The same decision holds for a short text. The reference reads a PDF with 50 characters or fewer again and stores the result. In `named-czech-short.pdf`, "částka za běžné zboží" became "astkazab zné zbozi" this way. Depaper stores the own text of a page that has no pictures. On a page with a picture the recognition reads both, as in the reference.

### Text of a PDF

PDFium gives the letters of a page with their places, and also an order. For lines with Arabic or Hebrew this order cannot be used. In `producer-chrome-arabic.pdf`, 34 of 66 words come out wrong, most of them with reversed letters. Chrome puts `ActualText` around single letters, and then PDFium leaves them in the order in which they were drawn. Numbers, brackets and Latin names in such lines have the same problem in other files. PDFium has no setting for this.

The places of the letters are right. So Depaper orders each line with at least one Arabic or Hebrew letter by these places: letters of one glyph stay together, marks follow the letter that they stand on, a gap between two glyphs makes a new word, and numbers and Latin words are turned back. With this order all 66 words are right. [`order.rs`](../../crates/processing/src/job/order.rs) has the rules, with tests. One case is open: in a line that is read from left to right, a number beside a Hebrew word can get the wrong place.

This is the text that Depaper stores and searches for every digital PDF, with default settings. #43 has a check for it.

The invisible text over a picture needs the opposite step. Viewers read by place, so the letters of an Arabic or Hebrew word must stand on the page as they would be drawn, the first one at the right, each with its marks. Written in reading order, 52 of the 66 words came out reversed when `producer-chrome-arabic.pdf` was turned into a picture. Now poppler and PDFium find all of them in the picture page.

PDFium takes one direction for all letters of a page that are drawn alone. On a page with few lines and some gaps it can take "from top to bottom" for a normal text, and then each letter has a line of its own. Depaper joins two such lines again if the second one goes on at the same height, where the first one ends.

The text has an empty line where the next line does not stand directly below the last one: after a gap of more than three line heights, and at the start of another column. `pdftotext` writes such lines, and the reference stores them. In 253 files of the tests and the reviews, Depaper agreed with `pdftotext` in 682 of 693 places. In the other 11, a table begins after a smaller gap.

Text recognition has the same step. Tesseract adds signs for the direction (U+200E and U+200F), which must be removed, or a search does not find the word. In Chinese and Japanese it gives nearly each letter as a word of its own. Depaper joins the letters that stand side by side, or a search for a word of two letters finds nothing.

### Picture files

The crate `uturis-picture` of [Uturis](https://github.com/stokaro/uturis) reads all picture files except HEIC. Uturis is a project of Stokaro under the MIT License, and ArcForge uses it too. The crates are not on crates.io, so `Cargo.toml` names one commit. The TIFF decoder and SVG renderer live there. Depaper still checks which content a logo can have and sets its size ([#408](https://github.com/stokaro/depaper/issues/408)).

The crate gives the pixels, the facts of the file, and what is missing. The rest is here, in `crates/processing/src/job/picture_file.rs`:

- which formats are documents: JPEG, PNG, TIFF, GIF, BMP and WebP. The crate can read more.
- the limit for the pixels, before a pixel is read
- the size of the page, white paper behind transparent parts, and colors that nobody knows
- what happens with a damaged file

| What is wrong | Result |
| --- | --- |
| A part of the picture is missing, because the file is cut | imported. The task has a note with the numbers of these pages, as for [office files](office-files.md), and the log says how many rows are missing |
| A part is damaged | the same. JPEG and PNG do not say how far the damage goes, so the note also says that a part can be wrong |
| Lines of a fax got lost | the same. A line that cannot be read looks like the line above it, and missing lines are white |
| A tenth of the rows or less is left | refused as damaged |
| The list of the pages in a TIFF file ends early | imported with the pages that are there, and with a note that others can be missing |
| The crate cannot say what is right, or nothing can be read | refused as damaged |

A person may have nothing but this file, so a page with a gap is better than none, and the original stays as it is. The archive file has the pixels that Depaper has read. A JPEG with such a note is not copied into it, because each program shows a damaged one in its own way.

A JPEG has no checksum, so Depaper cannot find all damage in it. In a test, 111 small JPEG files got one or two wrong bits and could still be read. 19 of them had a note. Of the other 92, 15 had clearly wrong pixels, and nothing says so. PNG has checksums.

The child process opens the file and gives it to the crate. So the crate never sees a path, and a large TIFF file does not have to fit into the memory.

### TIFF files

TIFF is a frame for many kinds of data. Depaper reads those that v3.6.3 reads: fax of the groups 3 and 4, LZW also in the form from before TIFF 6.0, Deflate, JPEG, PackBits, LZMA and Zstandard, BigTIFF, both orders of bytes and bits, palettes, and colors that are stored alone. The documentation of the crate has the complete list.

89 invented pages of these kinds went through v3.6.3 and Depaper (2026-12-23):

- v3.6.3 shows 66 of them upright, black on white and with all words, and so does Depaper. 29 have the same size on paper. The other 37 have 204 x 196 dpi, as faxes do. v3.6.3 takes 204 dpi for both directions, so its page is 4% too flat. Depaper keeps the right height, and its picture has 1728 x 2290 pixels in place of 1728 x 2200.
- 10 are right only in Depaper: colors with 16 bits, a BigTIFF file with the high byte first, compression 32771, and a fax with the normal resolution, which v3.6.3 shows with half the height.
- 13 are not right in v3.6.3. Depaper refuses two of them that v3.6.3 imports. Both are faxes whose file describes its compression wrongly, and v3.6.3 finds no word in them. Signed values other than gray with 8 bits are not supported in both.

The two numbers of a resolution can be different, as in a fax. Then Depaper makes the picture longer on one side, so that its pixels are square. If a mistake in the numbers would make it larger than `PAPERLESS_OCR_MAX_IMAGE_PIXELS` allows, Depaper does not use them, and the report says so. With 0, which is no limit for the file itself, the usual 100 million pixels count here. This holds for all kinds of pictures.

Before [#439](https://github.com/stokaro/depaper/issues/439), Depaper had its own code for this, and it showed some files wrong without a word: the rest of a fax line that ended too early was black, a palette with small values gave a black page, and a value beside the colors spoiled them in files with `Predictor` 2. [documents.md](../documents.md#tiff-files-with-wrong-pages) says how to read such documents again.

## The options

| Option | Result | Reason |
| --- | --- | --- |
| 1. The same programs as the reference | not chosen | Best known output, but GPL and AGPL programs and Python in the image, which the owner does not want. |
| 2. Only permissive engines, own PDF/A step | the chosen engines | The issue names it as the largest risk for the schedule. A trial made this risk smaller, and the crate `depaper-processing` followed. |
| 3. Only Rust, recognition included | rejected | The issue expects worse text and fewer languages than with Tesseract. Not tried. |
| 4. Start with 1, replace it with 2 step by step | **chosen**, and the first step is left out | See the top of this record. |

## Each row of the issue

| Work | In the reference | In Depaper |
| --- | --- | --- |
| Text recognition, page orientation | Tesseract with Leptonica | **started** |
| Language data | Tesseract data packages | **shipped**, the same codes |
| OCR control, text layer, archive file | OCRmyPDF | **replaced** by own code |
| Conversion to PDF/A | Ghostscript | **replaced** by own code |
| Page images, text of a PDF, page size | poppler-utils | **replaced** by PDFium |
| Repair of a PDF | qpdf | **started** |
| Cleaning of scans | unpaper | **replaced** by own code: leveling, and removal of dots, dark borders and shadows (#114) |
| Smaller color images | pngquant | **dropped** |
| Smaller black and white images | jbig2enc | **dropped** for now, replaced by CCITT group 4 from the crate `fax`. jbig2enc is under Apache-2.0 and can be added later. |
| Image to PDF without OCR | img2pdf | **replaced** by own code |
| PDF objects and metadata | pikepdf | **replaced** by own code |
| HEIC pictures | pillow-heif with libheif | **replaced** by the crate `craft-heif` of ArtCraft with the decoder `heic-rs`, linked. Both are written in Rust and contain no libheif. See [office-files.md](office-files.md#heic-pictures) for the reasons. |
| Barcodes | ZXing-C++ | **started**, as its program `ZXingReader`. A zone takes the first result. File metadata keeps every result on the selected pages of a PDF or TIFF. Splitting a stack belongs to #193. |
| File type | libmagic | **started**, as the program `file` |
| Font for text thumbnails | Liberation fonts | **built in** (#46): the letters of Liberation Serif, drawn by the crate `ab_glyph`. Chinese, Japanese and Korean signs come from the files of Droid Sans Fallback. The files of the font are also there for PDFs without their fonts. |
| Text and metadata of office files | separate service | **replaced** by `depaper-office` with Uturis and ArtCraft (#116), see [office-files.md](office-files.md) |
| Office files and mail to PDF | separate service with LibreOffice and a browser | **replaced** by the same crate (#116, #117) |

## Measurements

68 documents of [`crates/test-documents`](../../crates/test-documents/README.md) went through Depaper and through the reference v3.6.3. All of them are invented. Documents that came later are not in these tables. Both ran on the same machine, a Mac with Apple silicon, in Linux containers for arm64, with the languages `deu+eng+fra+ita+spa`. veraPDF 1.28.2 checked the archive files, and poppler read their words. Both are only test tools and not a part of Depaper.

### An archive file for every document

This is `PAPERLESS_ARCHIVE_FILE_GENERATION=always` with PDF/A-2. Each cell has the value of the reference first and of Depaper second. "Found" counts the words with the right letters in the stored text. "Pages kept" is only for Depaper. "Page off by" is the largest difference in width or height.

| Document | Words | Found | Wrong words | Pages kept | Page off by, points | Valid | Size, kB | Seconds |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `text.pdf` | 373 | 373 / 373 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | yes / yes | 30 / 31 | 1.1 / 0.0 |
| `text-languages.pdf` | 879 | 879 / 879 | 0 / 0 | 6 of 6 | 0.0 / 0.0 | yes / yes | 44 / 46 | 4.5 / 0.1 |
| `text-base-fonts.pdf` | 205 | 205 / 205 | 0 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 116 / 359 | 1.1 / 0.1 |
| `text-cmyk.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 28 / 38 | 3.1 / 0.0 |
| `text-transparent.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 25 / 25 | 1.1 / 0.0 |
| `text-page-sizes.pdf` | 349 | 349 / 349 | 0 / 0 | 3 of 3 | 0.0 / 0.0 | yes / yes | 30 / 30 | 1.1 / 0.1 |
| `text-script.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | **no** / yes | 25 / 25 | 1.0 / 0.0 |
| `text-links.pdf` | 58 | 58 / 58 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | **no** / yes | 16 / 16 | 0.8 / 0.1 |
| `text-tagged.pdf` | 35 | 35 / 35 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 196 / 224 | 1.1 / 0.0 |
| `text-50-letters.pdf` | 10 | 10 / 10 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 11 / 10 | 3.1 / 0.1 |
| `text-51-letters.pdf` | 10 | 10 / 10 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 12 / 10 | 4.0 / 0.0 |
| `named-cyrillic.pdf` | 261 | 261 / 261 | 0 / 0 | 1 of 3 | 0.0 / 0.0 | yes / yes | 248 / 460 | 1.0 / 0.2 |
| `named-polish.pdf` | 168 | 168 / 168 | 0 / 0 | 1 of 2 | 0.0 / 0.0 | yes / yes | 136 / 252 | 1.4 / 0.1 |
| `named-greek.pdf` | 162 | 125 / 162 | 5 / 0 | 1 of 2 | 0.0 / 0.0 | yes / yes | 30 / 228 | 1.5 / 0.1 |
| `named-czech-short.pdf` | 7 | 0 / 7 | 5 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 9 / 32 | 2.8 / 0.1 |
| `named-japanese.pdf` | 6 | 6 / 6 | 0 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 5 / 73 | 3.6 / 0.1 |
| `named-georgian.pdf` | 24 | 22 / 24 | 0 / 0 | – | 0.0 / – | yes / – | 127 / – | 9.1 / 0.9 |
| `form.pdf` | 38 | 38 / 38 | 0 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 65 / 123 | 1.0 / 0.1 |
| `mixed.pdf` | 552 | 542 / 543 | 10 / 9 | 3 of 3 | 0.1 / 0.1 | yes / yes | 950 / 1106 | 7.5 / 1.4 |
| `scan-gray.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.1 / 0.1 | yes / yes | 484 / 549 | 8.6 / 1.3 |
| `scan-black-white.pdf` | 552 | 541 / 536 | 11 / 16 | 3 of 3 | 0.1 / 0.1 | yes / yes | 83 / 78 | 3.7 / 1.5 |
| `scan-low-resolution.pdf` | 205 | 202 / 205 | 3 / 0 | 1 of 1 | 0.2 / 0.2 | yes / yes | 87 / 95 | 7.2 / 1.1 |
| `scan-noisy.pdf` | 205 | 130 / 205 | 140 / 1 | 1 of 1 | 0.1 / 0.1 | yes / yes | 1345 / 1526 | 9.8 / 1.4 |
| `scan-tilted.pdf` | 205 | 205 / 205 | 0 / 0 | 0 of 1 | 0.1 / 0.1 | yes / yes | 456 / 631 | 13.3 / 1.8 |
| `scan-turned.pdf` | 820 | 820 / 820 | 0 / 0 | 4 of 4 | 0.1 / 0.1 | yes / yes | 1860 / 2200 | 9.3 / 4.2 |
| `scan-with-text.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.1 / 0.1 | yes / yes | 631 / 549 | 3.4 / 0.1 |
| `scan-old-text.pdf` | 36 | 8 / 8 | 28 / 28 | 1 of 1 | 0.0 / 0.0 | yes / yes | 181 / 124 | 1.6 / 0.0 |
| `scan-tagged.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.1 / 0.1 | yes / yes | 484 / 549 | 8.7 / 1.3 |
| `scan-long.pdf` | 3739 | 3684 / 3662 | 55 / 77 | 20 of 20 | 0.2 / 0.2 | yes / yes | 352 / 372 | 5.9 / 5.7 |
| `scan-empty.pdf` | 0 | 0 / 0 | 0 / 0 | 1 of 1 | 0.1 / 0.1 | yes / yes | 275 / 325 | 18.8 / 0.1 |
| `producer-chrome.pdf` | 85 | 85 / 85 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | yes / yes | 29 / 31 | 3.1 / 0.0 |
| `producer-chrome-arabic.pdf` | 66 | 11 / 66 | 155 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 32 / 29 | 2.8 / 0.0 |
| `producer-chrome-hebrew.pdf` | 51 | 28 / 51 | 25 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 17 / 15 | 1.1 / 0.0 |
| `producer-macos.pdf` | 44 | 44 / 44 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 24 / 25 | 4.6 / 0.0 |
| `producer-libreoffice.pdf` | 50 | 50 / 50 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | yes / yes | 25 / 27 | 3.1 / 0.1 |
| `producer-latex.pdf` | 60 | 60 / 60 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 20 / 97 | 0.8 / 0.0 |
| `producer-xelatex.pdf` | 88 | 80 / 88 | 11 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 15 / 14 | 1.1 / 0.0 |
| `producer-cairo.pdf` | 50 | 50 / 50 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | yes / yes | 35 / 34 | 1.0 / 0.0 |
| `odd-hidden-text.pdf` | 19 | 19 / 19 | 0 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 18 / 36 | 0.8 / 0.1 |
| `odd-page-size.pdf` | 336 | 336 / 336 | 0 / 0 | 1 of 2 | 420.9 / 0.0 | yes / yes | 29 / 386 | 3.4 / 0.1 |
| `odd-layers.pdf` | 13 | 13 / 13 | 0 / 10 | 0 of 1 | 0.0 / 0.0 | **no** / yes | 12 / 37 | 0.8 / 0.1 |
| `odd-content-error.pdf` | 40 | failed / 40 | – / 0 | 0 of 4 | – / 0.0 | – / yes | – / 128 | – / 0.2 |
| `odd-default-color.pdf` | 205 | 205 / 205 | 0 / 0 | 1 of 1 | 0.0 / 0.0 | yes / yes | 25 / 25 | 5.4 / 0.0 |
| `odd-annotations.pdf` | 205 | 205 / 205 | 5 / 1 | 0 of 1 | 0.0 / 0.0 | **no** / yes | 26 / 378 | 1.5 / 0.1 |
| `odd-plan.pdf` | 16 | 16 / 16 | 0 / 0 | 0 of 1 | 0.0 / 0.0 | yes / yes | 54 / 251 | 3.1 / 0.3 |
| `odd-huge-page.pdf` | 12 | 12 / failed | 0 / – | – | 0.0 / – | **no** / – | 11 / – | 3.1 / – |
| `odd-pattern.pdf` | 0 | 0 / 0 | 0 / 0 | 0 of 1 | 246.6 / 0.0 | yes / yes | 276 / 45 | 6.1 / 27.0 |
| `damaged-table.pdf` | 373 | 373 / 373 | 0 / 0 | 2 of 2 | 0.0 / 0.0 | yes / yes | 30 / 31 | 5.4 / 0.0 |
| `damaged-start.pdf` | 373 | failed / 373 | – / 0 | – | – / 0.0 | – / yes | – / 31 | – / 0.1 |
| `damaged-end.pdf` | 192 | 192 / 192 | 0 / 0 | 1 of 3 | 0.0 / 0.0 | yes / yes | 27 / 364 | 3.7 / 0.2 |
| `page.png` | 205 | 205 / 205 | 0 / 0 | – | 0.1 / 0.1 | yes / yes | 83 / 109 | 2.8 / 0.8 |
| `page-no-resolution.png` | 205 | 205 / 205 | 0 / 0 | – | 5.7 / 0.1 | yes / yes | 82 / 109 | 3.1 / 0.8 |
| `page-transparent.png` | 205 | 0 / 205 | 0 / 0 | – | 0.1 / 0.1 | yes / yes | 11 / 109 | 4.4 / 0.8 |
| `page-palette.png` | 205 | 0 / 205 | 0 / 0 | – | 0.1 / 0.1 | yes / yes | 111 / 98 | 8.8 / 0.8 |
| `page-16-bit.png` | 205 | 205 / 205 | 0 / 0 | – | 0.1 / 0.1 | yes / yes | 83 / 109 | 2.8 / 0.9 |
| `page-arabic.png` | 35 | 1 / 1 | 27 / 34 | – | 0.2 / 0.2 | yes / yes | 75 / 48 | 2.8 / 0.8 |
| `page-hebrew.png` | 34 | 2 / 2 | 32 / 32 | – | 0.2 / 0.2 | yes / yes | 84 / 42 | 2.8 / 1.0 |
| `page-chinese.png` | 5 | 0 / 0 | 0 / 0 | – | 0.2 / 0.2 | yes / yes | 66 / 52 | 2.8 / 0.9 |
| `page-japanese.png` | 5 | 0 / 0 | 0 / 0 | – | 0.2 / 0.2 | yes / yes | 53 / 67 | 2.8 / 1.0 |
| `page.bmp` | 205 | 205 / 205 | 0 / 0 | – | 5.7 / 0.1 | yes / yes | 82 / 177 | 3.2 / 0.8 |
| `page.gif` | 205 | 205 / 205 | 0 / 0 | – | 5.7 / 0.1 | yes / yes | 82 / 177 | 3.2 / 0.8 |
| `page.webp` | 205 | 205 / 205 | 0 / 0 | – | 5.7 / 0.1 | yes / yes | 85 / 177 | 3.1 / 0.8 |
| `page.heic` | 205 | 205 / 205 | 0 / 0 | – | 5.7 / 0.1 | yes / yes | 85 / 195 | 3.1 / 0.9 |
| `pages.tif` | 552 | 540 / 538 | 12 / 14 | – | 0.2 / 0.2 | yes / yes | 349 / 436 | 3.4 / 1.0 |
| `pages-fax.tif` | 373 | 373 / 373 | 0 / 0 | – | 0.2 / 0.2 | yes / yes | 42 / 40 | 4.3 / 0.9 |
| `photo-turned.jpg` | 205 | 205 / 205 | 0 / 0 | – | 0.2 / 0.2 | yes / yes | 268 / 284 | 6.0 / 0.9 |
| `photo-profile.jpg` | 205 | 205 / 205 | 0 / 0 | – | 0.2 / 0.2 | yes / yes | 282 / 346 | 6.6 / 1.0 |
| `picture-cmyk.jpg` | 205 | failed / failed | – / – | – | – / – | – / – | – / – | – / – |

Both processed 64 of the documents, with 15,241 words. The reference found 14,429 of them and Depaper 15,021. The reference made 64 archive files, and veraPDF accepted 60 of them. Depaper made 63, and veraPDF accepted all. Together they have 11.0 MB in the reference and 14.5 MB in Depaper. The number of pages is the same everywhere. The import of `damaged-start.pdf` and `odd-content-error.pdf` failed in the reference (#115). Depaper refuses `odd-huge-page.pdf`, as #44 says, and the reference writes a file that is not valid. Both refuse `picture-cmyk.jpg` (#45).

How to read the numbers:

- **Seconds cannot be compared directly.** The time of the reference is the whole import, with the thumbnail and the search index. The time of Depaper is only the text and the archive file. The numbers do not show that Depaper is faster.
- `producer-chrome-arabic.pdf` and `producer-chrome-hebrew.pdf`: Depaper stores all words. poppler finds only about half of them in the archive file. The page is kept and equal to the original, and poppler finds the same number there.
- The `named-` files do not contain their fonts, apart from the last page of the first three, which is kept. In `named-czech-short.pdf` the reference stores what the recognition reads without the language `ces`, and no word is right. The text of `named-greek.pdf` has all 162 words in the reference if no archive file is made, and 125 with one. Depaper stores the own text in all these cases. The archive files were also compared by eye. In the reference, words are missing on the page in `named-greek.pdf`, four letters in `named-czech-short.pdf`, the whole text in `named-japanese.pdf` and the Georgian line in `named-georgian.pdf`. In Depaper, the first three have all letters, and the fourth has no archive file.
- `scan-noisy.pdf` has random dots that this project invented. The dot removal was written with this file at hand, and the removal of borders with `scan-borders.pdf`, `scan-dark-bars.pdf` and pictures of the same kind. How they work on real dirty scans is not known.
- `scan-long.pdf` and `scan-black-white.pdf`: Depaper finds a few words less than the reference. All of them are French words with a lost accent, such as `à`. Leaving out the cleaning, the leveling or the rotation changes nothing, and a higher resolution did not help on the pages that were tried.
- `page-transparent.png` is black letters on a transparent background. The reference makes a black page of it, as #45 says. In `page-palette.png` it finds no words either.
- `page-arabic.png` and the three pages after it have a language that was not configured here. See the next table for them.
- `odd-layers.pdf` has ten words in a layer that is switched off. Nobody sees them on the page, but they are in the text, so a search finds the document.
- `odd-pattern.pdf` has no text. Tesseract reads 1,516 words in its pattern and is sure of 6 percent of them. On each real page of the test documents it is sure of at least 79 percent. So Depaper leaves out the text of a page with more than 100 words if fewer than a tenth of them are sure, and the report says so. Tesseract also claims that the page lies on its side, so a page is turned only if words confirm it.
- The files of the reference that are not valid have an attached file in PDF/A-2 (`text-script.pdf`), an action that PDF/A does not allow (`text-links.pdf`), layers without a name for their settings, a note without a drawing, and a page that is too large.

With the **default settings**, the reference processed 66 documents and Depaper the same 66, with 15,293 words. The reference found 14,210 and Depaper 14,735. Both have an archive file in the same cases, with two exceptions, where only the reference has one: `named-georgian.pdf`, whose letters no free font has, and `damaged-end.pdf`. Depaper finds the text of the second file after the repair. `producer-chrome-arabic.pdf` has 34 of 66 words in the reference and `producer-chrome-hebrew.pdf` 30 of 51, in Depaper all of them.

### Other settings

The reference ran with 11 documents for each setting, Depaper with the same ones. The languages have their own pages.

| Setting | Result |
| --- | --- |
| `redo` | same words in 10 documents, 540 and 543 of 552 in `mixed.pdf`. The old wrong layer of `scan-old-text.pdf` is replaced in both. |
| `force` | same words in 10 documents, 542 and 543 in `mixed.pdf` |
| `off` | same words. The two pictures have no valid PDF/A in the reference, in Depaper they have. |
| `never` | same words, no archive file in both |
| output `pdf` | same words except for one in `mixed.pdf`. `odd-huge-page.pdf` has an archive file in both. |
| output `pdfa-1` | same words except for one in `mixed.pdf`, all files valid |
| `Gray` | same words except for one in `mixed.pdf`, all files valid |
| `PAPERLESS_OCR_IMAGE_DPI=300` | same page sizes: the setting counts only for a picture without a resolution, and with `off` for each picture. The words are the same too. |
| Arabic, `page-arabic.png` | 25 and 33 of 35 words |
| Hebrew, `page-hebrew.png` | 34 of 34 in both |
| Chinese and Japanese | 5 of 5 in both |

Depaper also converted these 68 documents to PDF/A-1 and PDF/A-3, with `Gray` and with `clean-final`. 65 documents have an archive file in each of these runs, and veraPDF accepted all of them. The other three are `odd-huge-page.pdf`, `picture-cmyk.jpg` and `named-georgian.pdf`.

### Files made to break converters

The [test files of veraPDF](https://github.com/veraPDF/veraPDF-corpus) (CC BY 4.0, not in this repository) are 2,694 PDFs, most of them with one deliberate error. For each of PDF/A-1b, 2b and 3b Depaper wrote 2,683 files, and veraPDF accepted all of them. 8 files are signed or protected and get no archive file. The other 3 were refused because of their page size.

For PDF/A-2b, 2,264 pages were kept and 441 became pictures. The most frequent reasons were an unknown encoding of a font (80 pages), patterns (44), `DeviceN` (36), overprint settings (28), `Separation` (26) and wrong widths of letters (20). 22 pages with known constructs became pictures because the comparison found a difference. For PDF/A-1b, 2,139 pages were kept and 566 became pictures.

The test also draws each kept page with poppler, the original beside the archive file. For 15 files, poppler shows a difference although PDFium shows none. Each of them was looked at. In 11 of them, poppler makes an own drawing for a note that has none, and the report names these notes. In the other 4 it treats a button, a field for a signature or a wrong color value differently than PDFium. The test has the list with the reasons, and any other difference fails.

### Memory

This is the highest sum of the resident memory of all processes of one conversion, and the largest single process, with the recognition of English. With five languages, `scan-long.pdf` needs 526 MB in all processes.

| Document | All processes | Largest one |
| --- | ---: | ---: |
| `text.pdf` | 34 MB | 28 MB |
| `text-base-fonts.pdf` | 54 MB | 49 MB |
| `page.png` | 76 MB | 60 MB |
| `photo-turned.jpg` | 87 MB | 66 MB |
| `scan-gray.pdf` | 121 MB | 85 MB |
| `mixed.pdf` | 147 MB | 92 MB |
| `odd-plan.pdf`, 36 million pixels | 263 MB | 257 MB |
| `scan-long.pdf`, 4 pages at a time | 344 MB | 94 MB |
| `scan-turned.pdf`, 4 pages at a time | 436 MB | 154 MB |

Depaper does not begin with a further page if all pages in work would have more than 36 million pixels together. The number of pages at the same time must depend on the memory of the machine (#182).

### How to measure again

`crates/processing/measure` has the scripts. `reference.py` imports the documents into a running reference through its public API, the program `depaper-processing` does the same work with Depaper, and `compare.py` prints the tables above. `memory.py` measures the memory of one command. The tests in `crates/processing/tests/engines` check the same documents without the reference, and CI runs them.

### What was not tried

- A file of Microsoft Word, see above.
- Digital PDFs with vertical text, or with other writing from right to left than Arabic and Hebrew.
- A free font for Arabic, Thai, Indian and other scripts that Liberation and Droid Sans Fallback do not have. A PDF with such text that does not contain its fonts gets no archive file, and the thumbnail of a text file has empty places there.
- Other viewers than PDFium and poppler. If PDFium itself shows a page wrongly, the comparison does not find it.
- Real scans. The project does not use real documents.
- A memory comparison with the reference.

## What is worse than in the reference

| Case | Reference | Depaper | Rule |
| --- | --- | --- | --- |
| Fonts that are not embedded | embeds a similar font, the page stays sharp at any size | picture with 300 dpi, about three times as large | rule 2 |
| Pages larger than A2 with such a font | not measured | picture with a lower resolution, for example 152 dpi for A0 | rule 2 |
| Filled-in forms | keeps vector text | the values are drawn into the page. It is kept if the form has embedded fonts, otherwise it is a picture. | rule 1 or 2 |
| CMYK | converts to RGB values | keeps the CMYK values and adds a color profile. The file is valid, the exact color can differ. | rule 1 |
| `Gray` | text stays text | every page becomes a gray picture: 408 kB instead of 30 kB for `text.pdf` | rule 2 |
| Patterns, spot colors, JPEG 2000 | not measured | picture | rule 2, the list can grow |
| Pages with notes, layers or a repaired content | mostly kept, but the file is not always valid | picture, about 350 kB for a full page of text instead of 30 kB | rule 2 |
| Pictures, and pages that were leveled or cleaned | smaller files | up to 2.3 times as large | none |
| Dirty scans | unpaper has more filters, for example for blurred and gray areas | the recognition reads the page without small dots, dark borders and shadows that have no words in them. The archive file loses the dots and the black lid of the scanner. | none |
| Attachments of a PDF | kept, also where the result is not valid | not in the archive file. The original keeps them. | #44 |
| A page with some millions of lines | imported | the import fails at the limit of 1 GB for one process, and the reason names the limit | see [The boundary](#the-boundary) |
| PDFs that everybody can open but not print or copy | archive file without this protection, if one is wanted | never an archive file. The text is the same. | #115 |
| Letters that no free font has or that nobody can know, in a PDF without its fonts | archive file without these letters | no archive file | see [above](#fonts-that-are-not-in-the-file) |
| A fax whose TIFF file describes its own compression wrongly | imported, but nobody can read the page | the same, or refused as damaged if almost no line is good | none |

### What the archive file loses

The original has all of these. The archive file does not, also on kept pages, and the report names each one:

| Loss | Note |
| --- | --- |
| structure for screen readers | on kept pages too. A screen reader gets the text, but no headings and tables. Not measured in the reference. |
| form fields | the value is drawn into the page |
| links and bookmarks that run a script, open another file or lead to nothing | all other ones stay, also on pages that became pictures |
| highlights, notes, stamps and other annotations | their look is drawn into the page, the text of a note is lost. An annotation without a picture of its own looks as PDFium draws it, and PDFium does not draw some kinds, for example lines. |
| attached files, actions that run by themselves, XFA forms, own page numbers | |
| colors for a printing press (PDF/X), marks where it cuts, effects for a presentation, scales of maps and plans | |
| metadata that only the XMP part has, and own entries in it | title, author, subject, keywords, program and date of the normal entries stay |
| drawings that contain themselves, or too many others | see [The boundary](#the-boundary) |
| layers | each page is as a viewer shows it first |
| signatures and the protection of the file | #115 makes no archive file in these cases. If everybody can open the file, the text recognition reads its scans. |
| what qpdf could not repair | the report has its first message. A page that is empty after the repair is named, for example in a file that was cut off. If qpdf refuses the file and PDFium opens it, Depaper goes on with a copy of the pages that PDFium can read. The copy has no bookmarks and no form fields, and the report says so. |
| pages that the file names and does not have | the document has all others, and the report names both numbers |
| resolution of a large page | see above |
| default color spaces of a page that became a picture | the picture has the colors that PDFium shows |

## Settings

All variables of #43, #44, #45 and #114 keep their meaning, with these details:

- `PAPERLESS_OCR_COLOR_CONVERSION_STRATEGY`: `Gray` makes the page gray. With `RGB`, `LeaveColorUnchanged`, `UseDeviceIndependentColor` and `CMYK` the colors stay as they are, and the file describes them with a profile. So `LeaveColorUnchanged` cannot lead to an invalid file here, and `CMYK` does not convert RGB colors.
- `PAPERLESS_THREADS_PER_WORKER` is the number of pages at the same time.

### `PAPERLESS_OCR_USER_ARGS`

The variable stays, with the same syntax. Depaper does not pass the values to a program. It knows a list of options and does the same thing itself. #199 has the complete list. The groups are:

| Options | What happens |
| --- | --- |
| `output_type`, `language`, `pages`, `image_dpi`, `max_image_mpixels`, `color_conversion_strategy`, `deskew`, `clean`, `clean_final`, `rotate_pages`, `rotate_pages_threshold`, `skip_text`, `redo_ocr`, `force_ocr`, `jobs` | same effect as the setting with this meaning |
| `title`, `author` | entries in the archive file |
| `invalidate_digital_signatures` | allows OCR of signed PDFs |
| `continue_on_soft_render_error` | accepted without an effect. A page that cannot be kept becomes a picture, so there are no such errors. |
| `optimize` | 0 and 1 change no picture. 2 and 3 allow JPEG with a lower quality. |
| `unpaper_args` | arguments that switch off a step are accepted. `--no-noisefilter` keeps the dots, `--no-blackfilter` keeps dark borders and shadows, and the others have no effect, because Depaper does not have these steps. Every other argument is refused by name, because unpaper is not there. |
| options that choose an engine or belong to one, for example `ocr_engine`, `rasterizer`, `pdfa_backend` and names that begin with `ghostscript_` or `rapidocr_` | refused by name |

The values can have each form that OCRmyPDF accepts, for example `"yes"` for true, and null for its own default. A wrong value is a warning too, and the option has no effect.

"Refused" means: status 400 in the API, and a warning at start for the environment (#199). A user never has to guess whether an option works.

## Other engines behind the same boundary

There are none. PDF/A files are made only by the own code.

Ghostscript could convert the pages that rule 2 makes to pictures, so fonts that are not embedded, `Gray` and rare constructs would stay sharp. OCRmyPDF could do the whole step for users who need `PAPERLESS_OCR_USER_ARGS` with its full meaning. This record kept the place for them open until the owner decided. The decision of 2026-12-24 is no: Depaper does not ship these programs and does not start them.

## Licenses and duties

This is a technical summary and not legal advice.

| Part | Version | License | In the image |
| --- | --- | --- | --- |
| Tesseract | 5.5.6 | Apache-2.0 | program, own build. The measurements above used 5.5.0 from Debian. |
| Leptonica | 1.87.0 | BSD-2-Clause | in the program Tesseract, without the libraries for kinds of pictures |
| Language data | 4.1.0 | Apache-2.0 | from [tessdata_fast](https://github.com/tesseract-ocr/tessdata_fast), the same files as in Debian |
| qpdf | 12.4.4 | Apache-2.0 | program, own build. The measurements above used 12.2.0 from Debian. |
| PDFium | 161.0.8218 | BSD-3-Clause and Apache-2.0, with parts under other permissive licenses | library with a fixed checksum from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) |
| `pdfium-render` | 0.9.8 | MIT or Apache-2.0 | linked. It needs `libloading` under the ISC license. |
| `uturis-picture`, `uturis-base` | the Uturis commit in crates/processing/Cargo.toml | MIT | linked, read picture files. They need `tiff` 0.11.3, `fax` 0.3.0 and `ruzstd` 0.9.1 under MIT, `lzma-rust2` 0.27.0 under Apache-2.0, and `weezl` 0.1.12 and `zune-jpeg` 0.5.19 under several permissive licenses. |
| `fax` | 0.3.0 | MIT | linked, writes black and white pictures into PDF files |
| `image`, `read-fonts` | 0.25.10, 0.47.0 | MIT or Apache-2.0 | linked |
| `skera`, `write-fonts` | 0.10.0, 0.56.0 | MIT or Apache-2.0 | linked, prepare subsets of verified Liberation fonts for PDF/A |
| `craft-heif`, `heic-rs` | commit c09cc994 of craft-libs, 0.1.4 | MIT or Apache-2.0 | linked, read HEIC pictures. The BSD notice of HM is with them, see [`xtask/origins.md`](../../xtask/origins.md#the-decoder-for-heic-pictures). |
| Color profiles from [Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles) | v2 micro | CC0-1.0 | built in |
| Liberation fonts | 2.1.5 | OFL-1.1 | files from the Debian package `fonts-liberation`, 4 MB, for PDFs without their fonts. Liberation Serif is also built into the program for the thumbnails of texts, with its license in `crates/processing/fonts`. |
| `ab_glyph` | 0.2.33 | Apache-2.0 | linked, draws the thumbnails of texts |
| `resvg`, `usvg`, `tiny-skia` | 0.51.0, 0.51.0, 0.12.0 | MIT or Apache-2.0, `tiny-skia` BSD-3-Clause | linked through Uturis, draw a logo in the format SVG. They need `arrayref` under the BSD-2-Clause license. |
| Droid Sans Fallback | 8.1.0r7 | Apache-2.0 | two files from the Debian package `fonts-droid-fallback`, 7.5 MB, for PDFs without their fonts |
| `file` | 5.48 | BSD-2-Clause style | program, own build |
| ZXing-C++ | 2.3.0 | Apache-2.0 | `ZXingReader` with its bundled libzueci (BSD-3-Clause) and the image headers of stb (MIT). Only the reader is built. |

Whoever publishes the image must:

- Add the license texts and copyright notices of all parts. For PDFium this is the whole folder `licenses` of the download.
- Say where the source of the parts under the MPL-2.0 is: some Go modules in Ptah, and the list of certificates. The files in `/usr/share/licenses/depaper` do that.
- Keep programs and libraries under the GPL, the LGPL and the AGPL out, see [An image without the GPL](#an-image-without-the-gpl).
- Leave out the decoder for HEIC pictures. They use HEVC, and the license of a decoder does not cover patents of others. The owner decided on 2027-01-02 that the public image and the Linux packages have no such decoder, as long as this question is open. The source code and its tests keep it. `image/Dockerfile` leaves it out unless `HEIC=yes` is set, and `--no-default-features` does so for `cargo build`. [HEIC pictures](../image.md#heic-pictures) says what users notice.
- Publish the list of all parts with versions and licenses (#63).

### Where PDFium comes from

[`tools/install-pdfium.sh`](../../tools/install-pdfium.sh) downloads the build of the version in the table for Linux and macOS, amd64 and arm64, and compares it with a checksum in the script. It also installs the license texts. The builds come from the project pdfium-binaries and not from Google. An own build needs the build tools of Chromium and was not tried.

- **The image** (#23) runs the script during its build and gives it the folder that has the program `depaper`. Depaper looks for the library in its own folder first, and then in the folders of `PATH`. For another place, `DEPAPER_PDFIUM` has the path of the library.
- **A developer** runs `cargo xtask check --engines`, which installs it to `target/pdfium`. For another place, `DEPAPER_PDFIUM` has the path of the library.

The binding `pdfium-render` contains `unsafe` code, but its interface does not, so `unsafe` stays forbidden in all crates of Depaper. Only the child process loads the library.

### An image without the GPL

Issue: [#264](https://github.com/stokaro/depaper/issues/264). Date: 2026-12-24.

The owner does not like GPL packages in the image, and asked for an image without them and without a loss of function. This answers the two questions that were open here: Ghostscript, OCRmyPDF and other programs under the GPL or the AGPL stay out, and so does JBIG-KIT, which the Tesseract of Debian loads.

A Linux distribution cannot be the base then. Debian has GNU programs for the shell and the tools, and glibc under the LGPL. Alpine Linux has BusyBox and its package manager, both under the GPL. So the image begins empty, and `image/Dockerfile` puts only the parts into it that [`image/parts.txt`](../../image/parts.txt) names.

| Question | Decision | Reason |
| --- | --- | --- |
| C library | musl, under the MIT License | glibc is under the LGPL. It would be allowed as a file of its own, with more duties. With the two changes below, Depaper is not slower with musl. |
| Tesseract, Leptonica, qpdf, `file` | own builds, each one a single file | The packages of all distributions bring libraries under the GPL or the LGPL. |
| Kinds of pictures for Tesseract | only those that Leptonica reads itself | Depaper reads all pictures itself and gives Tesseract PGM files. So libtiff with JBIG-KIT, libarchive, libcurl and others are not needed. |
| Shell | the shell of Oils as `bash`, and dash as `sh` | See "The shell" below. |
| Tools | uutils, toybox and single projects | [The document about the image](../image.md#own-scripts) lists them and the differences. |
| Start of the container | the program `depaper` itself | It needs no shell for it. |
| Scripts that need packages | [`image/debian/Dockerfile`](../../image/debian/Dockerfile), which users build themselves | Nobody passes on the programs of Debian this way. |

A TIFF file with the compression JBIG is not supported, as before. A file from `tiffcp -c jbig` failed in v3.6.3, in Depaper and also in the unchanged Tesseract of Debian.

**The check.** `cargo xtask image` runs in the build of the image, and so in CI. What protects the image is the table `image/parts.txt`: each file must be in a line of it, and each program needs a line with its own name, so none can hide in a folder for data or licenses. The line names the libraries inside of the program too. Each part needs a license from a short list, a version, and its license texts at the places in `image/license-texts.txt`. A file that `gzip` has packed must be the copy of the file beside it. The check also looks into each file for the usual words of the GNU licenses. Many programs under them do not have these words, so this is only a help for whoever adds a line. The same list of licenses holds for the Rust packages in the tools.

**The shell.** No shell without the GPL does everything that `bash` does. A script that stops with a message is acceptable, because its owner can repair it. One that does something else without a message is not, because nobody notices. So the shell with the fewest silent differences is in the image. These are the results of 264 short scripts, compared with `bash` 5.2.37 of Debian 13 and with the same tools:

| Shell | License | The same | Different, with a message | Different, without a message |
| --- | --- | ---: | ---: | ---: |
| Oils 0.38.0 | Apache-2.0 | 224 | 23 | 17 |
| zsh 5.9.3 with a start file for `bash` | MIT-Modern-Variant | 213 | 31 | 20 |
| zsh 5.9.3 with options only | MIT-Modern-Variant | 207 | 36 | 21 |
| brush 0.5.0 | MIT | 229 | 10 | 25 |
| gosh 3.15.0 | BSD-3-Clause | 209 | 24 | 31 |

- **brush** has the most scripts with the same result, but its silent differences are in common lines. With `set -e`, a script ends when the last command of a loop is a false `[ ... ] && ...`. Work in the background ends with the script. `wait $!` waits for everything and always gives 0.
- **zsh** has another language with options for the old one. It differs silently in more places than Oils, and stops at more.
- **Oils** has one silent difference that is likely to matter and is not repaired: `exec > >(tee file)`, which waits for ever. [The document about the image](../image.md#the-shell) has the list with a way around each one. The start of the container writes a line into the log if a script runs for more than a minute.

A review then found an error that these scripts did not have: with `set -e`, `while ...; done <file` ended the script without a message when the last condition in the loop was false. The same happened with each `for`, `if`, `case` and `{ }` that had a redirection. The developers of Oils had repaired it already, but after the release 0.38.0. So the build changes the release with four small patches in [`image/shells/repairs`](../../image/shells/repairs):

| Repair | From | Goes away with |
| --- | --- | --- |
| commands with a redirection and `set -e` | [2695](https://github.com/oils-for-unix/oils/pull/2695), merged in Oils | the next release |
| `$?` in a trap for `EXIT` | [2693](https://github.com/oils-for-unix/oils/pull/2693), merged in Oils | the next release |
| `exit` without a number in such a trap | [2694](https://github.com/oils-for-unix/oils/pull/2694), merged in Oils | the next release |
| `$RANDOM`, which was always empty | Depaper. Oils has a [report](https://github.com/oils-for-unix/oils/issues/2569) about it. | a release that has it |

364 new scripts have each of 14 kinds of command with each of 13 redirections, once with a false condition and once with an error at the end. Oils with the repairs does the same as `bash` in all of them. The other shells of the table did not run these.

The scripts are in [`image/test/shells`](../../image/test/shells), with eleven more short ones since the table and three in another form. CI runs them for each build of the image, and stops if a difference is new or gone.

Oils uses the library readline for the keys at a prompt, which is under the GPL. The build gives it libedit, under the license of BSD. One file of dash, a table with the names of signals, comes from a program under the GPL. `image/shells/signames.c` is a table of our own.

`sed` was chosen in the same way, with 61 lines: 4 silent differences and 6 with a message in toybox 0.8.15, and 6 and 2 in uutils 0.3.0.

**The speed and the memory.** The first build with musl was two to five times slower than one with glibc when 16 clients asked at the same time. There were two reasons:

- SQLite counted its memory, and took a lock for the whole program at each allocation. Depaper does not need these numbers. `.cargo/config.toml` switches them off for all builds. This alone made lists with glibc three times as fast.
- The allocator of musl has one lock for all threads. Builds for musl use mimalloc, for the C code in the program too.

mimalloc in its newest version, and with its usual settings, kept much more memory than the server on Debian. Many people run Depaper on a small computer at home, so this was the measure for the choice, and the speed only had to be as good as before. All builds but the first have SQLite without the numbers.

| Build | Memory at the start | after 12 sign-ins | after a scan of 20 pages | after 16 clients | Lists | Searches | Documents |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| glibc, before | 35 MB | 37 MB | 43 MB | 101 MB | 2.62 s | 1.86 s | 0.81 s |
| musl alone | 36 MB | 36 MB | 39 MB | 30 MB | 5.22 s | 9.00 s | 2.07 s |
| mimalloc 3 | 66 MB | 70 MB | 119 MB | 132 MB | 0.64 s | 1.46 s | 0.50 s |
| mimalloc 3, gives back at once | 61 MB | 69 MB | 88 MB | 102 MB | 0.66 s | 1.48 s | 0.50 s |
| mimalloc 2 | 45 MB | 49 MB | 128 MB | 73 MB | 0.73 s | 1.96 s | 0.44 s |
| mimalloc 2, gives back at once | 43 MB | 47 MB | 57 MB | 51 MB | 0.77 s | 1.63 s | 0.62 s |
| **the same, without pages of 2 MB** | 39 MB | 41 MB | 51 MB | 42 MB | 0.80 s | 1.72 s | 0.75 s |
| jemalloc, gives back at once | 39 MB | 41 MB | 46 MB | 90 MB | 0.57 s | 1.56 s | 0.49 s |
| jemalloc, the same with 4 arenas | 38 MB | 40 MB | 44 MB | 70 MB | 0.64 s | 1.76 s | 0.56 s |

The first three numbers are the resident memory of the server in a container with two processors on amd64, the highest of the runs. The others are from a server on arm64 with four processors: seconds for 3,000 lists of 50 documents, 3,000 searches and 6,000 single documents, with 16 clients at the same time, and 62 documents in SQLite. Each one is the median of 7 runs. The memory after 16 clients is the highest one after the searches or the single documents.

With mimalloc 2 set this way, the server kept at most 51 MB in these trials. During the sign-ins and the scan it had up to 120 MB for a moment, and the one with glibc 102 MB. The image sets `MIMALLOC_PURGE_DELAY=0` and `MIMALLOC_ALLOW_THP=0` for it. The programs that read documents start with an empty environment. They get the setting for the pages from the server, but not the one for the delay, and they end soon. jemalloc is a little smaller, but not with many clients. Its build also has a fixed size of a memory page. By its documentation, it does not run on a computer with larger pages, such as a Raspberry Pi 5 with its usual system. This was not tested.

**The price on amd64.** With a delay of 0, each request returns memory to Linux and takes it again. A review found that this is slower on amd64, so a delay of 1 millisecond was measured too. The numbers are seconds, with the seconds of the processors that the server used in brackets, each the median of 7 runs in turn. Each server had two processors, on a computer with other work at the same time.

| Build | 3,000 lists | 3,000 searches | 6,000 documents | Memory after the scan, 4 trials |
| --- | ---: | ---: | ---: | ---: |
| glibc, before | 5.56 (10.96) | 9.62 (13.80) | 1.37 (2.90) | not measured here |
| **mimalloc 2, delay 0** | 4.67 (9.25) | 10.22 (14.89) | 2.71 (5.48) | 55 to 56 MB |
| mimalloc 2, delay 1 | 3.17 (6.34) | 7.92 (12.25) | 0.90 (1.92) | 59, 125, 127 and 149 MB |

A delay of 1 is faster in everything, but the server often keeps the memory of the scan: mimalloc looks at the delay only when somebody asks for memory again, and a quiet server does not. So the delay stays 0. A single document takes half a millisecond this way with 16 clients.

A Tesseract of its own is also faster: 5.5.6 needed 11 to 13 seconds for 36 scanned pages on arm64, and 5.5.0 of Debian 21 to 23 seconds. [Some texts change](../image.md#texts-of-old-documents).

## Consequences

- The own PDF/A step is code that Depaper must keep correct. Each change needs a run of the independent validator, on the test documents and on the files of veraPDF. The validator alone is not enough: the comparison of each kept page belongs to the step itself. The workflow `engines.yml` runs both when the crate changes, on amd64 and arm64.
- A hostile file can stop one call, but not the server. The tests have a list of such files, and they change the test documents at random. The own reader and writer also have a test with changed files that runs without the engines.
- `hayro`, a PDF renderer in Rust, could replace PDFium later. It was not tried.

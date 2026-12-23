# Engines for text recognition, PDF/A and PDF repair

Issue: [#41](https://github.com/stokaro/depaper/issues/41). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

The issue recommends option 4: Tesseract, qpdf and PDFium from the start, OCRmyPDF and Ghostscript as separate programs until Depaper's own PDF/A output passes an independent validator. This record leaves out the step with OCRmyPDF and Ghostscript, for two reasons. Both programs are copyleft, and shipping such programs needs a separate yes of the owner. The question is asked and not answered. And the own output passed the validator in the trial below. If the yes comes, only the section [Other engines behind the same boundary](#other-engines-behind-the-same-boundary) changes.

This record is a decision with a trial. Depaper has no document processing yet. #42 to #46 build it.

## Decision

Depaper uses programs and libraries under permissive licenses, and writes the text layer and the PDF/A file itself.

| Work | Engine | How |
| --- | --- | --- |
| Text recognition, orientation of a page | Tesseract with Leptonica | started as a program |
| Repair, decryption, form values as page content | qpdf | started as a program |
| Page pictures, text and page size of a PDF | PDFium | loaded by a child process of Depaper that lives only for one task |
| Reading pictures, leveling, cleaning | Rust | in the same child process |
| Text layer, PDF/A file | Rust, with `lopdf` for the objects of a PDF | in the same child process |

The rules for child processes are in the [server architecture](server-architecture.md).

### The boundary

`depaper-processing` has one entrance for this work. The rest of Depaper does not know which engine is behind it. The entrance has three calls, because #43 must know the text of a PDF before it decides about OCR, and #46 needs only one picture. The file is only read in all of them.

| Wanted | In | Out | For |
| --- | --- | --- | --- |
| **Facts** | file, type | number of pages, own text of each page, the mark "tagged", signed or not, protected or not | #43, #115 |
| **Text, archive file, or both** | file, type, settings | text of each page, the archive file if it is wanted, and the report | #43, #44, #45, #114 |
| **Picture of a page** | file, type, number of the page, width and largest height in pixels | the picture, upright and on white | #46 |

The settings are: languages, output type, mode, cleaning, leveling, rotation and its threshold, color, last page for OCR, and resolution. Each call also has limits for pixels, time and memory.

The **report** says for each page what happened to it: kept, a picture and why, turned, leveled, cleaned. It also names each loss, see [What the archive file loses](#what-the-archive-file-loses). The caller writes it to the log.

An **error** has a type, so that the caller can tell the person what to do:

| Error | Example |
| --- | --- |
| about the file | damaged and not to repair, needs a password, signed, a page that PDF/A does not allow, over a limit |
| about the settings | a value that is not supported, a language without data |
| about the installation | a program is missing, was stopped by the system, or took too long |

The third kind says nothing about the file. An import must not call a file damaged because qpdf or Tesseract did not start. The exit code shows the difference: qpdf ends with 0, with 3 if it repaired something, and with 2 if it could not read the file. No exit code, or 126 and 127 from a shell, means that it did not run.

The caller decides whether an archive file is wanted (#44) and which text is stored (#43).

### What happens to a page

Three rules, in this order:

1. **Kept.** The page stays as it is, with its fonts and vector graphics. A page without text gets an invisible text layer. All of these must be true:
   - Depaper knows every construct on the page and knows that PDF/A allows it. This is a list of known things, not a list of forbidden ones. It covers the operators in the content and also the entries of the page, of its pictures, forms, fonts and marks. An unknown entry is a reason for rule 2.
   - The whole content follows the grammar of PDF. Some libraries stop at the first error and give back what they read before it (`lopdf` does), and then the rest of the page is gone.
   - PDFium draws the page before and after the conversion. No pixel differs visibly, and no word is lost. The trial draws with 100 dpi and allows a difference of 32 of 255 for each color.
2. **Picture.** Otherwise the page becomes a picture with 300 dpi. PDFium draws it from the original file. Its own words, or the recognized ones, lie on it as invisible text. The report names the reason.
3. **Refused.** If PDF/A does not allow the page itself, because a side is shorter than 3 or longer than 14,400 points (about 5 m), there is no archive file. The import fails, as #44 says. The reason names the page and the two settings that let the file in: `PAPERLESS_OCR_OUTPUT_TYPE=pdf` and `PAPERLESS_ARCHIVE_FILE_GENERATION=never`.

The list and the comparison need each other. The comparison finds what the code does wrong with a construct that it claims to know. The list finds what PDFium does not show: PDFium ignores `UserUnit` and the default color spaces of a page, so both pictures are equally wrong. The validator finds neither. It accepted every wrong page that the review of this record found.

Depaper never marks a file as PDF/A if one of its pages did not pass rule 1 or 2. The original is only read and stays as it is.

With the default settings, a PDF with usable text gets no archive file at all (#44). So these rules matter for scans, for PDFs with both kinds of pages, and for `PAPERLESS_ARCHIVE_FILE_GENERATION=always`.

### Large pages

A picture for rule 2 or for the text recognition has at most 36 million pixels, and at most 32,000 on one side. A larger page gets a lower resolution, and the report names it. So a page up to A2 has 300 dpi, A1 has 215, A0 has 152, and a page of 2 x 2 m has 76. In the trial, no process needed more than 422 MB for such a page. Without the limit, an A0 plan needed 1.5 GB, and the page of 2 x 2 m failed.

This limit is about pages that Depaper draws. `PAPERLESS_OCR_MAX_IMAGE_PIXELS` is about pictures that come with a file (#45).

### What a kept page can have

The trial keeps the constructs in the first row. #44 must also keep the second row, because usual programs write it. A step that turns every page into a picture would pass the validator, but it would not be useful.

| | Fonts, all of them embedded | Other constructs |
| --- | --- | --- |
| Kept by the trial | TrueType with WinAnsiEncoding, with MacRomanEncoding, or as symbols without an encoding; TrueType for Identity-H (`CIDFontType2`) | paths, clipping, forms, marks with `ActualText`, transparency (not in PDF/A-1), shadings, gray, RGB and CMYK colors, color profiles, default color spaces, palettes, JPEG, CCITT and Flate pictures with masks |
| Must be kept too (#44) | Type 1, Type 1C, CFF for Identity-H (`CIDFontType0`), Type 3, encodings with own `Differences` | links and bookmarks |
| A picture is good enough at first | fonts that are not embedded or damaged | patterns, spot colors (`Separation`, `DeviceN`), JPEG 2000, inline pictures, overprint settings, halftones, layers that are switched off, palettes with CMYK colors |

There is a test file for each usual producer in `crates/test-documents`:

| Program | File | Fonts | In the trial |
| --- | --- | --- | --- |
| Chrome | `producer-chrome.pdf` | TrueType for Identity-H, Type 3 for signs and emoji | page 1 picture, page 2 kept |
| Chrome, Arabic and Hebrew | `producer-chrome-arabic.pdf` | TrueType for Identity-H, `ActualText` around single letters | kept |
| macOS | `producer-macos.pdf` | TrueType with MacRomanEncoding | kept |
| LibreOffice | `producer-libreoffice.pdf` | page 1 TrueType as symbols, page 2 Type 1 | page 1 kept, page 2 picture |
| pdfTeX | `producer-latex.pdf` | Type 1 with own `Differences` | picture |
| cairo | `producer-cairo.pdf` | page 1 TrueType, page 2 Type 1C | page 1 kept, page 2 picture |

No file covers Microsoft Word and `CIDFontType0`. #44 adds them.

### Text of a PDF

PDFium gives the letters of a page with their places, and also an order. For lines with Arabic or Hebrew this order cannot be used. In `producer-chrome-arabic.pdf`, 34 of 66 words come out wrong, most of them with reversed letters. Chrome puts `ActualText` around single letters, and then PDFium leaves them in the order in which they were drawn. Numbers, brackets and Latin names in such lines have the same problem in other files. PDFium has no setting for this.

The places of the letters are right. So Depaper orders each line with at least one Arabic or Hebrew letter by these places: letters of one glyph stay together, marks follow the letter that they stand on, a gap makes a new word, and numbers and Latin words are turned back. With this order all 66 words are right. [`order.rs`](../../trials/document-engines/src/order.rs) in the trial has the rules, with tests. One case is open: in a line that is read from left to right, a number beside a Hebrew word can get the wrong place.

This is the text that Depaper stores and searches for every digital PDF, with default settings. #43 has a check for it.

The invisible text over a picture needs the opposite step. Viewers read by place, so the letters of an Arabic or Hebrew word must stand on the page as they would be drawn, the first one at the right, each with its marks. Written in reading order, 52 of the 66 words came out reversed when `producer-chrome-arabic.pdf` was turned into a picture. Now poppler and PDFium find all of them in the picture page.

One try with recognition worked too: the same page as a PNG picture, with the data for Arabic, Hebrew and English. Tesseract read 57 of 66 words and missed one line. poppler and PDFium find each word that it read. Tesseract adds signs for the direction (U+200E and U+200F), which must be removed, or a search does not find the word.

## The options

| Option | Result | Reason |
| --- | --- | --- |
| 1. The same programs as the reference | not chosen | Best known output, but GPL and AGPL programs and Python in the image. Needs the owner's yes. |
| 2. Only permissive engines, own PDF/A step | the chosen engines | The issue names it as the largest risk for the schedule. The trial made this risk smaller. |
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
| Cleaning of scans | unpaper | **replaced** by own code: leveling and removal of dots |
| Smaller color images | pngquant | **dropped** |
| Smaller black and white images | jbig2enc | **dropped** for now, replaced by CCITT group 4 from the crate `fax`. jbig2enc is under Apache-2.0 and can be added later. |
| Image to PDF without OCR | img2pdf | **replaced** by own code |
| PDF objects and metadata | pikepdf | **replaced** by the crate `lopdf`, linked |
| HEIC pictures | pillow-heif with libheif | **replaced** by the crate `heif-oxide`, linked. It is written in Rust and contains no libheif. |
| Barcodes in a zone | ZXing-C++ | **started**, as its program `ZXingReader`. Not tried here, it belongs to #193. |
| File type | libmagic | **started**, as the program `file`. Not tried here, it belongs to #42. |
| Font for text thumbnails | Liberation fonts | **shipped** (#46) |
| Office text and metadata | Apache Tika | own container of the administrator, called over HTTP, not shipped (#116) |
| Office and mail to PDF | Gotenberg | own container of the administrator, called over HTTP, not shipped (#116) |

## The trial

The trial is in [`trials/document-engines`](../../trials/document-engines/README.md). It converts 44 synthetic documents from [`crates/test-documents`](../../crates/test-documents/README.md). The first 29 are compared with the reference v3.6.3. Both ran on the same machine, a Mac with Apple silicon, in Linux containers for arm64 with four processors, with the languages `deu+eng+fra`, an archive file for every document, and otherwise the default settings. veraPDF checked the files. It is only a test tool and not a part of Depaper.

Each cell has the value of the reference first and of the trial second. "Found" counts words with the right letters. "Page off by" is the largest difference in width or height.

| Document | Words | Found | Wrong words | Page off by, points | Valid | Size, kB | Seconds |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `text.pdf` | 373 | 373 / 373 | 0 / 0 | 0.0 / 0.0 | yes / yes | 30 / 30 | 1.6 / 0.0 |
| `text-languages.pdf` | 879 | 879 / 879 | 0 / 0 | 0.0 / 0.0 | yes / yes | 44 / 46 | 1.2 / 0.0 |
| `text-base-fonts.pdf` | 205 | 205 / 205 | 0 / 0 | 0.0 / 0.1 | yes / yes | 116 / 378 | 1.9 / 0.2 |
| `text-cmyk.pdf` | 205 | 205 / 205 | 0 / 0 | 0.0 / 0.0 | yes / yes | 28 / 38 | 1.5 / 0.0 |
| `text-transparent.pdf` | 205 | 205 / 205 | 0 / 0 | 0.0 / 0.0 | yes / yes | 25 / 25 | 1.3 / 0.0 |
| `text-page-sizes.pdf` | 349 | 349 / 349 | 0 / 0 | 0.0 / 0.0 | yes / yes | 30 / 30 | 1.3 / 0.0 |
| `text-script.pdf` | 205 | 205 / 205 | 0 / 0 | 0.0 / 0.0 | **no** / yes | 25 / 25 | 1.6 / 0.0 |
| `form.pdf` | 38 | 38 / 38 | 0 / 0 | 0.0 / 0.1 | yes / yes | 65 / 67 | 1.5 / 0.1 |
| `mixed.pdf` | 552 | 542 / 541 | 10 / 10 | 0.1 / 0.1 | yes / yes | 950 / 1106 | 12.5 / 1.3 |
| `scan-gray.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 484 / 549 | 9.4 / 1.1 |
| `scan-black-white.pdf` | 552 | 541 / 536 | 11 / 16 | 0.1 / 0.1 | yes / yes | 83 / 78 | 3.7 / 1.4 |
| `scan-low-resolution.pdf` | 205 | 202 / 205 | 3 / 0 | 0.2 / 0.2 | yes / yes | 87 / 95 | 4.6 / 0.8 |
| `scan-noisy.pdf` | 205 | 124 / 205 | 142 / 1 | 0.1 / 0.1 | yes / yes | 1345 / 1526 | 10.8 / 1.2 |
| `scan-tilted.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 456 / 631 | 12.2 / 2.7 |
| `scan-turned.pdf` | 820 | 820 / 820 | 0 / 0 | 0.1 / 0.1 | yes / yes | 1860 / 2199 | 12.7 / 3.4 |
| `scan-with-text.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 631 / 549 | 3.9 / 0.0 |
| `scan-long.pdf` | 3739 | 3684 / 3655 | 55 / 84 | 0.2 / 0.2 | yes / yes | 352 / 371 | 9.9 / 4.8 |
| `scan-empty.pdf` | 0 | 0 / 0 | 0 / 0 | 0.1 / 0.1 | yes / yes | 275 / 325 | 18.6 / 0.1 |
| `damaged-table.pdf` | 373 | 373 / 373 | 0 / 0 | 0.0 / 0.0 | yes / yes | 30 / 30 | 7.9 / 0.0 |
| `damaged-start.pdf` | 373 | import failed / 373 | – / 0 | – / 0.0 | – / yes | – / 30 | – / 0.0 |
| `page.png` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 83 / 109 | 2.8 / 0.7 |
| `page-no-resolution.png` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 2.8 / 0.7 |
| `page-transparent.png` | 205 | 0 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 11 / 109 | 8.1 / 0.7 |
| `page.bmp` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 4.1 / 0.7 |
| `page.gif` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 2.9 / 0.7 |
| `page.webp` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 85 / 109 | 6.4 / 0.7 |
| `page.heic` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 85 / 159 | 6.7 / 0.7 |
| `pages.tif` | 552 | 540 / 538 | 12 / 14 | 0.2 / 0.1 | yes / yes | 349 / 436 | 3.5 / 1.0 |
| `photo-turned.jpg` | 205 | 205 / 205 | 0 / 0 | 0.2 / 0.2 | yes / yes | 268 / 390 | 8.8 / 1.3 |

Without `damaged-start.pdf`, these are 11,712 words. The reference found 11,335 of them and the trial 11,587. In the reference, 11,302 words lie at the right place, in the trial 11,564. All files together have 8.0 MB in the reference and 9.7 MB in the trial.

How to read the numbers:

- **Seconds cannot be compared directly.** The time of the reference is the whole import, with the thumbnail and the search index. The time of the trial is only the archive file and the text. The trial cannot be used to say that Depaper is faster.
- `scan-noisy.pdf` has random dots that this project invented. The dot removal was written with this file at hand. How it works on real dirty scans is not known.
- `page-transparent.png` is black letters on a transparent background. The reference makes a black page of it, as #45 says.
- `text-script.pdf` contains an attachment. The reference keeps it in a PDF/A-2b file, where it is not allowed. So one of its 28 files is not valid.
- The import of `damaged-start.pdf` failed in the reference (#115).

**New documents.** The review of this record showed that the first 29 documents have no rare constructs and no file of a usual program. These 15 were added. The reference did not run on them.

| Document | Words | Found | Wrong words | Pages kept | Valid | Size, kB | Seconds |
| --- | ---: | ---: | ---: | ---: | --- | ---: | ---: |
| `producer-chrome.pdf` | 85 | 85 | 0 | 1 of 2 | yes | 151 | 0.1 |
| `producer-chrome-arabic.pdf` | 66 | 66 | 0 | 1 of 1 | yes | 29 | 0.0 |
| `producer-macos.pdf` | 44 | 44 | 0 | 1 of 1 | yes | 25 | 0.0 |
| `producer-libreoffice.pdf` | 50 | 50 | 0 | 1 of 2 | yes | 60 | 0.1 |
| `producer-latex.pdf` | 60 | 60 | 0 | 0 of 1 | yes | 76 | 0.1 |
| `producer-cairo.pdf` | 50 | 50 | 0 | 1 of 2 | yes | 61 | 0.1 |
| `odd-hidden-text.pdf` | 19 | 19 | 0 | 0 of 1 | yes | 36 | 0.0 |
| `odd-page-size.pdf` | 336 | 336 | 0 | 1 of 2 | yes | 386 | 0.2 |
| `odd-layers.pdf` | 13 | 13 | 10 | 0 of 1 | yes | 37 | 0.1 |
| `odd-content-error.pdf` | 40 | 40 | 0 | 0 of 4 | yes | 127 | 0.2 |
| `odd-default-color.pdf` | 205 | 205 | 0 | 1 of 1 | yes | 25 | 0.0 |
| `odd-annotations.pdf` | 205 | 205 | 1 | 0 of 1 | yes | 378 | 0.2 |
| `odd-plan.pdf` | 16 | 16 | 0 | 0 of 1 | yes | 250 | 0.4 |
| `odd-pattern.pdf` | 0 | 0 | 1516 | 0 of 1 | yes | 54 | 23.5 |
| `damaged-end.pdf` | 192 | 192 | 0 | 1 of 3 | yes | 366 | 0.3 |

How to read these numbers:

- "Pages kept" is low on purpose. Most `odd-` files have a construct that a list of known things must stop, and the first version of the trial kept several of them although they had changed. The producer files show what #44 still has to do.
- `odd-pattern.pdf` has no text. Tesseract reads 1,516 words in its pattern, is sure of none of them, and needs 24 seconds. It also says, with the confidence 31.8, that the page lies on its side. The threshold is 12. So one rule in #114 is new: a page is turned only if words confirm it.
- `odd-layers.pdf` has ten words in a layer that is switched off. Nobody sees them on the page, but they are in the text, so a search finds the document.

| Other settings | Documents | Valid, reference | Valid, trial |
| --- | ---: | ---: | ---: |
| `pdfa-1` | 10, trial 44 | 10 | 44 |
| `pdfa-3` | trial 44 | not run | 44 |
| `clean-final` | 10, trial 44 | 10 | 44 |
| `Gray` | 10, trial 44 | 10 | 44 |

**Files made to break converters.** The [test files of veraPDF](https://github.com/veraPDF/veraPDF-corpus) (CC BY 4.0, not in this repository) are 2,694 PDFs, most of them with one deliberate error. For each of PDF/A-1b, 2b and 3b the trial wrote 2,690 files, and veraPDF accepted all of them. The trial refused the other 4 files because of their page size.

For PDF/A-2b, 2,167 pages were kept and 545 became pictures. The most frequent reasons were the encoding of a TrueType font (102 pages), Type 1 and CFF fonts (42), Type 3 fonts (42), patterns (40), `DeviceN` (36) and inline pictures (33). 23 pages with known constructs became pictures because the comparison found a difference.

At 50 dpi, 21 pages differ from the source in more than 0.5 percent of their area, by up to 19 percent. All 21 became pictures, and no kept page is among them. 14 have fine patterns, which look different after each change of the resolution, and 7 have text in special fonts, with a difference below 1 percent. For PDF/A-1b it is one page more.

These numbers come from a run with rotation. An earlier version of this record had numbers of a run without it and did not say so. With rotation, 12 pages with patterns were turned by 180 degrees then. With the new rule none is turned.

**Memory.** The highest sum of all processes of one conversion was 152 MB for one scanned page. With four pages at a time it was 442 MB for a scan of 20 pages with 200 dpi, and 641 MB for four pages with 300 dpi that lie on their side. A digital PDF needed 22 MB. The largest process of all had 422 MB, for a page of 36 million pixels. The trial does not begin with a further page if all pages in work would have more than 36 million pixels together. The number of pages at the same time must depend on the memory of the machine (#182).

**Size.** The image of the trial has 0.4 GB, with three languages and without a server. The image of the reference has 3.9 GB.

### What was not tried

- The trial ran on arm64 only. The programs exist for amd64 too.
- The modes `redo` and `force`, the page limit, and signed PDFs.
- Text recognition in languages other than German, English and French, except for one page in Arabic and Hebrew. The invisible text for Chinese and Japanese needs its own test.
- Digital PDFs with vertical text, or with other writing from right to left than Arabic and Hebrew.
- Other viewers than PDFium. If PDFium itself shows a page wrongly, the comparison does not find it.
- Real scans. The project does not use real documents.
- A memory comparison with the reference.

## What is worse than in the reference

| Case | Reference | Depaper | Rule |
| --- | --- | --- | --- |
| Fonts that are not embedded | embeds a similar font, the page stays sharp at any size | picture with 300 dpi, about three times as large | rule 2 |
| Pages larger than A2 with such a font | not measured | picture with a lower resolution, for example 152 dpi for A0 | rule 2 |
| Filled-in forms | keeps vector text | the values are drawn into the page. It is kept if the form has embedded fonts, otherwise it is a picture. | rule 1 or 2 |
| CMYK | converts to RGB values | keeps the CMYK values and adds a color profile. The file is valid, the exact color can differ. | rule 1 |
| `Gray` | text stays text | every page becomes a gray picture: 405 kB instead of 30 kB for `text.pdf` | rule 2 |
| Type 1, CFF and Type 3 fonts, usual in files of LaTeX, of print shops and of Chrome | not measured | the trial makes a picture. The product must keep them. | #44 |
| Patterns, spot colors, JPEG 2000, inline pictures | not measured | picture | rule 2, the list can grow |
| Pictures, and pages that were leveled or cleaned | smaller files | up to 1.9 times as large | none |
| Dirty scans | unpaper has more filters, for example for dark borders and shadows | only dots are removed | none |
| Links and bookmarks | kept | the trial loses them. The product must keep them on kept pages (#44). | #44 |
| Attachments of a PDF | kept, also where the result is not valid | not in the archive file. The original keeps them. | #44 |

### What the archive file loses

The original has all of these. The archive file does not, also on kept pages, and the report names each one:

| Loss | Note |
| --- | --- |
| structure for screen readers | on kept pages too. A screen reader gets the text, but no headings and tables. Not measured in the reference. |
| form fields | the value is drawn into the page |
| highlights, notes, stamps and other annotations | their look is drawn into the page, the text of a note is lost. An annotation without a picture of its own makes the page a picture, so that it looks as in PDFium. |
| attached files, actions that run by themselves, XFA forms, own page numbers | |
| layers | each page is as a viewer shows it first |
| signatures and the protection of the file | #115 makes no archive file in these cases |
| what qpdf could not repair | the report has its first message. A page that is empty after the repair is named, for example in a file that was cut off. |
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
| `unpaper_args` | arguments that switch off a step are accepted. Every other argument is refused by name, because unpaper is not there. |
| options that choose an engine or belong to one, for example `ocr_engine`, `rasterizer`, `pdfa_backend` and names that begin with `ghostscript_` or `rapidocr_` | refused by name |

"Refused" means: status 400 in the API, and a warning at start for the environment (#199). A user never has to guess whether an option works.

## Other engines behind the same boundary

This section is the only one that changes with a yes of the owner to copyleft programs.

Today: none. PDF/A files are made only by the own code.

With a yes: Ghostscript could convert the pages that rule 2 makes to pictures today, so fonts that are not embedded, `Gray` and rare constructs would stay sharp. OCRmyPDF could do the whole step for users who need `PAPERLESS_OCR_USER_ARGS` with its full meaning. Each of them would be a second implementation of the boundary above, started as a separate program and never linked. The rules for a page, the settings and the callers stay the same. The image would get the programs, and the duties below would get longer.

## Licenses and duties

This is a technical summary and not legal advice.

| Part | Version in the trial | License | In the image |
| --- | --- | --- | --- |
| Tesseract | 5.5.0 | Apache-2.0 | program from Debian |
| Leptonica | 1.84.1 | BSD-2-Clause | library from Debian |
| Language data | 4.1.0 | Apache-2.0 | from Debian |
| qpdf | 12.2.0 | Apache-2.0 | program, own build |
| PDFium | 161.0.8218 | BSD-3-Clause and Apache-2.0, with parts under other permissive licenses | library with a fixed checksum from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) |
| `pdfium-render` | 0.9.8 | MIT or Apache-2.0 | linked. It needs `libloading` under the ISC license. |
| `lopdf`, `fax`, `tiff` | 0.48.0, 0.3.0, 0.11.3 | MIT | linked |
| `image`, `heif-oxide`, `ttf-parser` | 0.25.10, 0.4.0, 0.25.1 | MIT or Apache-2.0 | linked |
| Color profiles from [Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles) | v2 micro | CC0-1.0 | built in |
| Liberation fonts | 2.1.5 | OFL-1.1 | files |
| ZXing-C++, `file` | not in the trial | Apache-2.0, BSD-2-Clause style | later, see above |

Whoever publishes the image must:

- Add the license texts and copyright notices of all parts. For PDFium this is the whole folder `licenses` of the download.
- Offer the source of the copyleft parts that come from Debian, in the same versions, for as long as the image can be downloaded. The base system has such parts, and so have `bash` and `gpg`, which #23 needs. Debian's Tesseract also brings some as libraries, for example JBIG-KIT (GPL-2.0 or later), librtmp and GnuTLS (LGPL). None of them is linked into Depaper. See the open question below.
- Build qpdf from its source with its own cryptography. The packages of Debian and the downloads of the qpdf project contain GnuTLS (LGPL). A build of 12.4.4 without it worked on arm64.
- Consider patents. HEIC pictures use HEVC, and the license of a decoder does not cover patents of others. The build needs a switch that leaves HEIC out. The patents on HEVC were not examined here.
- Publish the list of all parts with versions and licenses (#63).

### Open question for the owner

The question about GPL and AGPL programs has a second part. Tesseract is under Apache-2.0, but the program from Debian loads JBIG-KIT, which is under GPL-2.0 or later, through its library for TIFF files. May the image contain it?

- **With a yes,** the package from Debian stays, with the duty to offer the source.
- **With a no,** the image needs an own build of Leptonica and Tesseract without TIFF files. Depaper reads TIFF files itself and gives Tesseract another format, so nothing is lost. The build and its updates are then work of this project. This was not tried.

Until there is an answer, no image with Tesseract is published.

`libloading` needs the ISC license on the list in `deny.toml`. It is permissive. The pull request that adds the crate adds it there.

## Consequences

- #42 to #46 can start. `depaper-processing` begins with the boundary above.
- The own PDF/A step is code that Depaper must keep correct. Each change needs a run of the independent validator, on the test documents and on the files of veraPDF. The validator alone is not enough: the comparison of each kept page belongs to the step itself. #44 brings both checks to CI.
- The code of the trial stays a trial. It has one file per concern and passes the checks above, but it has no limit for time, no typed errors, and tests only for a few parts. #44 writes the product code with the trial as a source of knowledge.
- `hayro`, a PDF renderer in Rust, could replace PDFium later. It was not tried.

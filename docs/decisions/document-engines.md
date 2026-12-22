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

`depaper-processing` has one entrance for this work. The rest of Depaper does not know which engine is behind it.

- **In:** a file that is only read, its type, and the settings: languages, output type, mode, cleaning, leveling, rotation and its threshold, color, last page for OCR, resolution, and limits for pixels, time and memory.
- **Out:** the archive file, the text of each page, and for each page what happened to it. Or an error with a type: damaged, needs a password, signed, too large, a setting is not supported, PDF/A does not allow it, the engine failed.

The caller decides whether an archive file is wanted (#44) and which text is stored (#43).

### What happens to a page

Three rules, in this order:

1. **Kept.** The page stays as it is, with its fonts and vector graphics. A page without text gets an invisible text layer. This happens only if Depaper knows every construct on the page and knows that PDF/A allows it. The check is a list of known things, not a list of forbidden ones.
2. **Picture.** Otherwise the page becomes a picture with 300 dpi. Its own words, or the recognized ones, lie on it as invisible text. The report names the reason.
3. **Refused.** If PDF/A does not allow the page itself, because a side is shorter than 3 or longer than 14,400 points (about 5 m), there is no archive file. The import fails, as #44 says. The reason names the page and the two settings that let the file in: `PAPERLESS_OCR_OUTPUT_TYPE=pdf` and `PAPERLESS_ARCHIVE_FILE_GENERATION=never`.

Depaper never marks a file as PDF/A if one of its pages did not pass rule 1 or 2. The original is only read and stays as it is.

With the default settings, a PDF with usable text gets no archive file at all (#44). So these rules matter for scans, for PDFs with both kinds of pages, and for `PAPERLESS_ARCHIVE_FILE_GENERATION=always`.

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

The trial is in [`trials/document-engines`](../../trials/document-engines/README.md). It converts 29 synthetic documents from [`crates/test-documents`](../../crates/test-documents/README.md) and compares them with the reference v3.6.3. Both ran on the same machine, a Mac with Apple silicon, in Linux containers for arm64 with four processors, with the languages `deu+eng+fra`, an archive file for every document, and otherwise the default settings. veraPDF checked the files. It is only a test tool and not a part of Depaper.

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
| `mixed.pdf` | 552 | 542 / 541 | 10 / 10 | 0.1 / 0.1 | yes / yes | 950 / 1106 | 12.5 / 1.6 |
| `scan-gray.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 484 / 549 | 9.4 / 1.4 |
| `scan-black-white.pdf` | 552 | 541 / 536 | 11 / 16 | 0.1 / 0.1 | yes / yes | 83 / 78 | 3.7 / 1.7 |
| `scan-low-resolution.pdf` | 205 | 202 / 205 | 3 / 0 | 0.2 / 0.2 | yes / yes | 87 / 95 | 4.6 / 1.0 |
| `scan-noisy.pdf` | 205 | 124 / 205 | 142 / 1 | 0.1 / 0.1 | yes / yes | 1345 / 1526 | 10.8 / 1.3 |
| `scan-tilted.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 456 / 631 | 12.2 / 2.9 |
| `scan-turned.pdf` | 820 | 820 / 820 | 0 / 0 | 0.1 / 0.1 | yes / yes | 1860 / 2199 | 12.7 / 1.4 |
| `scan-with-text.pdf` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 631 / 549 | 3.9 / 0.0 |
| `scan-long.pdf` | 3739 | 3684 / 3655 | 55 / 84 | 0.2 / 0.2 | yes / yes | 352 / 371 | 9.9 / 5.2 |
| `scan-empty.pdf` | 0 | 0 / 0 | 0 / 0 | 0.1 / 0.1 | yes / yes | 275 / 325 | 18.6 / 0.1 |
| `damaged-table.pdf` | 373 | 373 / 373 | 0 / 0 | 0.0 / 0.0 | yes / yes | 30 / 30 | 7.9 / 0.0 |
| `damaged-start.pdf` | 373 | import failed / 373 | – / 0 | – / 0.0 | – / yes | – / 30 | – / 0.0 |
| `page.png` | 205 | 205 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 83 / 109 | 2.8 / 1.2 |
| `page-no-resolution.png` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 2.8 / 0.9 |
| `page-transparent.png` | 205 | 0 / 205 | 0 / 0 | 0.1 / 0.1 | yes / yes | 11 / 109 | 8.1 / 0.8 |
| `page.bmp` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 4.1 / 0.9 |
| `page.gif` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 82 / 109 | 2.9 / 1.1 |
| `page.webp` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 85 / 109 | 6.4 / 1.0 |
| `page.heic` | 205 | 205 / 205 | 0 / 0 | 5.7 / 0.1 | yes / yes | 85 / 159 | 6.7 / 1.2 |
| `pages.tif` | 552 | 540 / 538 | 12 / 14 | 0.2 / 0.1 | yes / yes | 349 / 436 | 3.5 / 1.4 |
| `photo-turned.jpg` | 205 | 205 / 205 | 0 / 0 | 0.2 / 0.2 | yes / yes | 268 / 390 | 8.8 / 1.6 |

Without `damaged-start.pdf`, these are 11,712 words. The reference found 11,335 of them and the trial 11,587. In the reference, 11,302 words lie at the right place, in the trial 11,564. All files together have 8.0 MB in the reference and 9.7 MB in the trial.

How to read the numbers:

- **Seconds cannot be compared directly.** The time of the reference is the whole import, with the thumbnail and the search index. The time of the trial is only the archive file and the text. The trial cannot be used to say that Depaper is faster.
- `scan-noisy.pdf` has random dots that this project invented. The dot removal was written with this file at hand. How it works on real dirty scans is not known.
- `page-transparent.png` is black letters on a transparent background. The reference makes a black page of it, as #45 says.
- `text-script.pdf` contains an attachment. The reference keeps it in a PDF/A-2b file, where it is not allowed. So one of its 28 files is not valid.
- The import of `damaged-start.pdf` failed in the reference (#115).

| Other settings | Documents | Valid, reference | Valid, trial |
| --- | ---: | ---: | ---: |
| `pdfa-1` | 10, trial 29 | 10 | 29 |
| `pdfa-3` | trial 29 | not run | 29 |
| `clean-final` | 10 | 10 | 10 |
| `Gray` | 10 | 10 | 10 |

**Files made to break converters.** The [test files of veraPDF](https://github.com/veraPDF/veraPDF-corpus) (CC BY 4.0, not in this repository) are 2,694 PDFs, most of them with one deliberate error. For each of PDF/A-1b, 2b and 3b the trial wrote 2,690 files, and veraPDF accepted all of them. The trial refused the other 4 files because of their page size. The first run was not like this: 14 files claimed PDF/A and broke a rule. These cases are fixed, and they are the reason for the list of known things in rule 1. For PDF/A-2b, 2,124 pages were kept and 588 became pictures. At 50 dpi, 21 pages differ from the source in more than 0.5 percent of their area: 14 pages with fine patterns, by up to 19 percent, and 7 pages with text in special fonts, by less than 1 percent. All 21 are pages that became pictures.

**Memory.** One scanned page needed 143 MB at most, a scan with 20 pages 177 MB with one page at a time and 548 MB with four. A digital PDF needed 4 MB. The number of pages at the same time must depend on the memory of the machine (#182).

**Size.** The image of the trial has 0.4 GB, with three languages and without a server. The image of the reference has 3.9 GB.

### What was not tried

- The trial ran on arm64 only. The programs exist for amd64 too.
- The modes `redo` and `force`, the page limit, signed PDFs and PDFs with a password.
- Text recognition in languages other than German, English and French. The invisible text for Arabic, Chinese and Japanese needs its own test.
- Real scans. The project does not use real documents.
- A memory comparison with the reference.

## What is worse than in the reference

| Case | Reference | Depaper | Rule |
| --- | --- | --- | --- |
| Fonts that are not embedded | embeds a similar font, the page stays sharp at any size | picture with 300 dpi, about three times as large | rule 2 |
| Filled-in forms | keeps vector text | the values are drawn into the page. It is kept if the form has embedded fonts, otherwise it is a picture. | rule 1 or 2 |
| CMYK | converts to RGB values | keeps the CMYK values and adds a color profile. The file is valid, the exact color can differ. | rule 1 |
| `Gray` | text stays text | every page becomes a gray picture: 405 kB instead of 30 kB for `text.pdf` | rule 2 |
| Less common constructs: patterns, spot colors, CFF and Type 1 fonts, JPEG 2000, inline pictures | not measured | picture | rule 2, the list can grow |
| Pictures, and pages that were leveled or cleaned | smaller files | up to 1.9 times as large | none |
| Dirty scans | unpaper has more filters, for example for dark borders and shadows | only dots are removed | none |
| Links and bookmarks | kept | the trial loses them. The product must keep them on kept pages (#44). | #44 |
| Attachments of a PDF | kept, also where the result is not valid | not in the archive file. The original keeps them. | #44 |

A page that became a picture has the same look and the same words, but it loses links, form fields and the structure for screen readers. The user still has the original with all of them.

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
- Offer the source of the copyleft parts that come from Debian, in the same versions, for as long as the image can be downloaded. The base system has such parts, and so have `bash` and `gpg`, which #23 needs. Debian's Tesseract also brings some as libraries, for example JBIG-KIT (GPL-2.0 or later), librtmp and GnuTLS (LGPL). None of them is linked into Depaper.
- Build qpdf from its source with its own cryptography. The packages of Debian and the downloads of the qpdf project contain GnuTLS (LGPL). A build of 12.4.4 without it worked on arm64.
- Consider patents. HEIC pictures use HEVC, and the license of a decoder does not cover patents of others. The build needs a switch that leaves HEIC out. The patents on HEVC were not examined here.
- Publish the list of all parts with versions and licenses (#63).

`libloading` needs the ISC license on the list in `deny.toml`. It is permissive. The pull request that adds the crate adds it there.

## Consequences

- #42 to #46 can start. `depaper-processing` begins with the boundary above.
- The own PDF/A step is code that Depaper must keep correct. Each change needs a run of the independent validator, on the test documents and on the files of veraPDF. #44 brings this check to CI.
- The code of the trial stays a trial. It has one file per concern and passes the checks above, but it has no limits for time and memory, no typed errors and no tests of its own. #44 writes the product code with the trial as a source of knowledge.
- `hayro`, a PDF renderer in Rust, could replace PDFium later. It was not tried.

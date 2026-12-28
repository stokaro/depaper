# Import checks for the ordinary set

The [test document generator](README.md) writes `facts.json` beside the originals. Look up a file by name for its description, words in reading order and their positions. None of the files below has a barcode. See the [barcode samples](README.md#scans-with-barcodes) for those.

The table gives the number of source pages, the first complete calendar date printed in reading order and the expected result in Depaper with archive file generation set to `always` and PDF/A-2 output. A dash means no full date. A report number such as `2025-0318` or a month and year alone do not count. The stored date can depend on metadata, the language, recognition and the [date settings](../../docs/imports.md#the-date-on-the-paper).

| File | Pages | Printed date | Depaper |
| --- | ---: | --- | --- |
| `text.pdf` | 2 | 2025-03-14 | Import |
| `text-languages.pdf` | 6 | 2025-03-14 | Import |
| `text-base-fonts.pdf` | 1 | 2025-03-14 | Import |
| `text-cmyk.pdf` | 1 | 2025-03-14 | Import |
| `text-transparent.pdf` | 1 | 2025-03-14 | Import |
| `text-page-sizes.pdf` | 3 | 2025-03-14 | Import |
| `text-script.pdf` | 1 | 2025-03-14 | Import |
| `text-links.pdf` | 2 | – | Import |
| `text-tagged.pdf` | 1 | – | Import |
| `text-properties.pdf` | 1 | 2025-03-14 | Import |
| `text-properties-broken.pdf` | 1 | 2025-03-14 | Import |
| `text-50-letters.pdf` | 1 | – | Import |
| `text-51-letters.pdf` | 1 | – | Import |
| `named-cyrillic.pdf` | 3 | 2024-10-19 | Import |
| `named-polish.pdf` | 2 | 2025-02-04 | Import |
| `named-greek.pdf` | 2 | 2025-07-07 | Import |
| `named-czech-short.pdf` | 1 | – | Import |
| `named-japanese.pdf` | 1 | – | Import |
| `named-georgian.pdf` | 1 | – | Import |
| `form.pdf` | 1 | 2011-06-09 | Import |
| `mixed.pdf` | 3 | 2025-03-14 | Import |
| `scan-gray.pdf` | 1 | 2025-03-14 | Import |
| `scan-black-white.pdf` | 3 | 2025-03-14 | Import |
| `scan-low-resolution.pdf` | 1 | 2025-03-14 | Import |
| `scan-noisy.pdf` | 1 | 2025-03-14 | Import |
| `scan-tilted.pdf` | 1 | 2025-03-14 | Import |
| `scan-tilted-pages.pdf` | 3 | 2025-03-14 | Import |
| `scan-tilted-slip.pdf` | 1 | – | Import |
| `scan-turned-tilted.pdf` | 3 | 2025-03-14 | Import |
| `scan-turned.pdf` | 4 | 2025-03-14 | Import |
| `scan-with-text.pdf` | 1 | 2025-03-14 | Import |
| `scan-old-text.pdf` | 1 | 2025-04-21 | Import |
| `scan-tagged.pdf` | 1 | 2025-03-14 | Import |
| `scan-long.pdf` | 20 | 2024-09-03 | Import |
| `scan-borders.pdf` | 3 | 2025-03-14 | Import |
| `scan-dark-bars.pdf` | 8 | – | Import |
| `scan-short-turned.pdf` | 1 | – | Import |
| `scan-empty.pdf` | 1 | – | Import |
| `producer-chrome.pdf` | 2 | – | Import |
| `producer-chrome-arabic.pdf` | 1 | 2026-05-12 | Import |
| `producer-chrome-hebrew.pdf` | 1 | 2025-11-23 | Import |
| `producer-macos.pdf` | 1 | – | Import |
| `producer-libreoffice.pdf` | 2 | – | Import |
| `producer-latex.pdf` | 1 | – | Import |
| `producer-xelatex.pdf` | 1 | 2024-09-09 | Import |
| `producer-cairo.pdf` | 2 | – | Import |
| `odd-hidden-text.pdf` | 1 | – | Import |
| `odd-page-size.pdf` | 2 | 2025-03-14 | Import |
| `odd-layers.pdf` | 1 | – | Import |
| `odd-content-error.pdf` | 4 | – | Import |
| `odd-default-color.pdf` | 1 | 2025-03-14 | Import |
| `odd-annotations.pdf` | 1 | 2025-03-14 | Import |
| `odd-plan.pdf` | 1 | 2022-02-03 | Import |
| `odd-huge-page.pdf` | 1 | – | Refuse |
| `odd-pattern.pdf` | 1 | – | Import |
| `odd-slanted-lines.pdf` | 1 | – | Import |
| `damaged-table.pdf` | 2 | 2025-03-14 | Import |
| `damaged-start.pdf` | 2 | 2025-03-14 | Import |
| `damaged-end.pdf` | 3 | 2023-10-01 | Import |
| `page.png` | 1 | 2025-03-14 | Import |
| `page-no-resolution.png` | 1 | 2025-03-14 | Import |
| `page-transparent.png` | 1 | 2025-03-14 | Import |
| `page-palette.png` | 1 | 2025-03-14 | Import |
| `page-16-bit.png` | 1 | 2025-03-14 | Import |
| `page-arabic.png` | 1 | – | Import |
| `page-hebrew.png` | 1 | – | Import |
| `page-chinese.png` | 1 | – | Import |
| `page-japanese.png` | 1 | – | Import |
| `page.bmp` | 1 | 2025-03-14 | Import |
| `page.gif` | 1 | 2025-03-14 | Import |
| `page.webp` | 1 | 2025-03-14 | Import |
| `page.heic` | 1 | 2025-03-14 | Import |
| `pages.tif` | 3 | 2025-03-14 | Import |
| `pages-fax.tif` | 2 | 2025-03-14 | Import |
| `photo-turned.jpg` | 1 | 2025-03-14 | Import |
| `photo-profile.jpg` | 1 | 2025-03-14 | Import |
| `photo-profile.heic` | 1 | 2025-03-14 | Import |
| `picture-cmyk.jpg` | 1 | 2025-03-14 | Refuse |

## Files to check closely

- In the [comparison of 68 documents](../../docs/decisions/document-engines.md#an-archive-file-for-every-document), paperless-ngx v3.6.3 also refused `picture-cmyk.jpg`. It processed `odd-huge-page.pdf`, but veraPDF rejected the result. It failed on `odd-content-error.pdf` and `damaged-start.pdf`, which Depaper could read. The comparison gives the text and archive results for every file in that run.
- A file that needs repair can still import. On Linux, qpdf gave warnings for `odd-content-error.pdf` and the three files starting with `damaged-`. Poppler drew the pages of every PDF except `damaged-end.pdf`, which ends inside the last page. Expect a warning and an empty third page after repair in Depaper. ImageMagick read all the pictures.
- In `text-properties-broken.pdf`, only the metadata is incomplete. In `odd-slanted-lines.pdf` the lack of words is intentional.

## Uploads of the ten later examples

On December 28, 2026, we uploaded each file below to an empty test archive on each server. We used the version 10 API, English recognition and the default settings of a Depaper development build. The reference was paperless-ngx v3.6.3 with `PAPERLESS_OCR_OUTPUT_TYPE=pdf`. All twenty tasks succeeded. Every download of an original matched the bytes we sent. The PDF page counts agreed. Neither server reported a page count for the HEIC picture.

These figures compare the stored text with `facts.json`. Convert both to lowercase and take each run of Unicode letters and digits as a word. Count each occurrence at most once and ignore the order. The dates are the ones both servers stored. “Upload day” means that no date from the paper was used in this run.

| File | Source words | In v3.6.3 | In Depaper | Date |
| --- | ---: | ---: | ---: | --- |
| text-properties.pdf | 212 | 212 | 212 | 2025-03-14 |
| text-properties-broken.pdf | 212 | 212 | 212 | 2025-03-14 |
| scan-tilted-pages.pdf | 636 | 216 | 636 | 2025-03-14 |
| scan-tilted-slip.pdf | 25 | 0 | 25 | Upload day |
| scan-turned-tilted.pdf | 636 | 262 | 636 | 2025-03-14 |
| scan-borders.pdf | 636 | 499 | 636 | 2025-03-14 |
| scan-dark-bars.pdf | 360 | 360 | 360 | Upload day |
| scan-short-turned.pdf | 25 | 2 | 1 | Upload day |
| odd-slanted-lines.pdf | 0 | 0 | 0 | Upload day |
| photo-profile.heic | 212 | 212 | 212 | 2025-03-14 |

The upside-down slip `scan-short-turned.pdf` has too few words for a confident turn. The [rotation test](../processing/tests/engines/scans.rs) checks what happens when the threshold drops from 12 to 2. These invented scans do not measure accuracy on real mail.

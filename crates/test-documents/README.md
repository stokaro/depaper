# Test documents

Synthetic documents for the tests of Depaper: digital PDFs, scans, pictures, three damaged files and PDFs with rare constructs. The text is invented, so no test needs a real letter.

```sh
cargo run -p depaper-test-documents -- <folder>
```

This writes all documents into the folder, and `facts.json` with the expected facts: the kind and the size of each page, and each word with its place. Tests in Rust call `depaper_test_documents::create(<name>)` and get the same facts as values. `src/lib.rs` has the list, with one sentence about each document.

## Rules

- The same version of the crate makes the same bytes on every system. A test compares them with `tests/checksums.txt`. After an intended change, the test prints the new list.
- Random dots and grains come from a generator with a fixed start value.
- Places are in points from the top left corner of the upright page. A box of a word reaches from the top of the capitals to the bottom of the descenders.
- A new document needs a reason: a case that no other document covers.
- Large files are made when they are needed and are not committed.

The names tell the group: `text-`, `scan-`, `page` and `photo-` are usual documents. `odd-` has PDFs that are allowed but rare, where a converter easily changes a page without saying so. `producer-` has files of real programs.

## Files that are not made by code

`fonts/` has two fonts of the [Liberation Fonts](https://github.com/liberationfonts/liberation-fonts) 2.1.5 under the SIL Open Font License 1.1, see `fonts/LICENSE`. They are only used here and are not a part of the program.

`files/producers/` has PDFs of the usual programs, because each of them writes fonts and text in its own way. The source of each file is beside it. `<name>.words` has the size of each page and each word with its place. The places in the two files of Chrome come from the page that Chrome printed, the other ones from `pdftotext -bbox` of poppler.

| File | Made with | Fonts in the PDF |
| --- | --- | --- |
| `chrome.pdf` | Chrome 159 on macOS, `--headless=new --no-pdf-header-footer --allow-file-access-from-files --print-to-pdf` | TrueType with Identity-H, Type 3 for the signs |
| `chrome-arabic.pdf` | the same | TrueType with Identity-H, with `ActualText` around single letters |
| `macos.pdf` | macOS 27.3, `swift macos.swift <folder with the fonts>` | TrueType with MacRomanEncoding |
| `libreoffice.pdf` | LibreOffice 26.8, `soffice --convert-to odt`, then `--convert-to pdf` | TrueType as symbols, without an encoding, Type 1 |
| `latex.pdf` | pdfTeX 1.40.26, `pdflatex` | Type 1 with own encodings |
| `cairo.pdf` | cairo 1.18.4 and Pango 1.56.3, `python3 cairo-pages.py cairo.pdf` | TrueType with WinAnsiEncoding, Type 1C |

A file from Microsoft Word is missing, and so is a file with an OpenType font with CFF outlines and Identity-H (`CIDFontType0`). The PDFs contain parts of these fonts: Liberation, Noto Naskh Arabic and Noto Color Emoji under the SIL Open Font License 1.1, and Latin Modern 2.005 under the GUST Font License 1.0.

`files/page.heic` shows the same page as `page.png`. No library with a permissive license writes this format, so it was converted once on macOS 27.3, with `page.png` from this crate:

```sh
sips -s format tiff -m "/System/Library/ColorSync/Profiles/sRGB Profile.icc" page.png --out page.tiff
sips -s format heic -s formatOptions 50 page.tiff --out page.heic
```

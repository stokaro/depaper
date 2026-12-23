# Document engines

Can Depaper make searchable PDF/A files with programs and libraries under permissive licenses only? This trial belongs to the [decision about the engines](../../docs/decisions/document-engines.md), which has the results.

It is a trial, not a part of Depaper. It has a workspace and a lock file of its own, `cargo xtask check` does not build it, and CI does not run it. It has a limit for the pixels of a page, but none for time, and no typed errors. Do not use it for real documents.

## Run it

The programs run in containers without a network. The build needs about 3 GB of space on the Docker host.

```sh
cargo run -p depaper-test-documents -- <documents>
cd trials/document-engines
DOCKER_CONTEXT=<context> ./run.sh <documents> <results> [name=value ...]
DOCKER_CONTEXT=<context> ./check.sh <documents> <results>
```

`run.sh` makes one PDF/A file for each document and a report beside it: the text, what happened to each page, and in `lost` what the file does not have although the original has it. `check.sh` writes `measures.jsonl`, which compares each file with the expected words and page sizes, and `validation.txt` from [veraPDF](https://verapdf.org/). It prints the number of valid files and the name of each other one.

| Setting | Values | Default |
| --- | --- | --- |
| `part` | 1, 2, 3 for PDF/A-1b, 2b, 3b | 2 |
| `clean` | `none`, `clean`, `clean-final` | `clean` |
| `deskew`, `rotate` | `true`, `false` | `true` |
| `threshold` | confidence for a rotation | 12 |
| `color` | `RGB`, `Gray` | `RGB` |
| `jobs` | pages at the same time | 4 |

For the same numbers of the reference, start a paperless-ngx container with an own test user, and give its address and login to `reference.py`. The script uses only the public API. Then run `check.sh` on its results.

## Parts

| File | Content |
| --- | --- |
| `src/main.rs` | commands, the way of a picture through the engines, and of a scanned page |
| `src/pdf.rs` | the way of a PDF through the engines |
| `src/qpdf.rs` | qpdf: repair, decryption, annotations as page content |
| `src/viewer.rs` | PDFium: page pictures, text, places of words, limit for pixels |
| `src/order.rs` | order of the letters in lines with Arabic or Hebrew, for reading and for writing |
| `src/ocr.rs` | Tesseract: words, orientation |
| `src/picture.rs` | reading pictures, leveling, removal of dots |
| `src/keep.rs`, `src/fonts.rs` | which pages may stay as they are |
| `src/syntax.rs` | reads the whole content of a page, or says where it is wrong |
| `src/check.rs` | comparison of a page before and after |
| `src/losses.rs` | what the archive file does not have |
| `src/archive.rs` | the PDF/A file and the invisible text |
| `src/geometry.rs` | places on turned pages |
| `src/measure.rs` | comparison with the expected facts |

`profiles/` has two color profiles from [Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles) under CC0-1.0. The crates have permissive licenses. `libloading` is under ISC, which is not on the list of the project yet.

## Known limits

- Links, bookmarks, attachments and the structure for screen readers are not carried over. The report names them.
- A page with patterns, spot colors, inline pictures, JPEG 2000 or a font that is not embedded becomes a picture. So does a page with a font of the kinds Type 1, Type 1C, Type 3 and CIDFontType0, or with a TrueType font whose encoding has own `Differences`. The product must keep these fonts (#44).
- A picture has 300 dpi, or fewer if the page would have more than 36 million pixels.
- The modes `redo` and `force` are not covered. A signed file is converted, and the report says that the signature is lost. A file that needs a password is refused.
- A number between Hebrew and Latin text can get the wrong place in a line that is read from left to right.
- When the trial reads its own invisible text back, two Arabic words with a very small space can become one. Other viewers read them right.

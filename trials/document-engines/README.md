# Document engines

Can Depaper make searchable PDF/A files with programs and libraries under permissive licenses only? This trial belongs to the [decision about the engines](../../docs/decisions/document-engines.md), which has the results.

It is a trial, not a part of Depaper. It has a workspace and a lock file of its own, `cargo xtask check` does not build it, and CI does not run it. It has no limits for time and memory. Do not use it for real documents.

## Run it

The programs run in containers without a network. The Docker context must not be a shared one that is short of space: the build needs about 3 GB.

```sh
cargo run -p depaper-test-documents -- <documents>
cd trials/document-engines
DOCKER_CONTEXT=<context> ./run.sh <documents> <results> [name=value ...]
DOCKER_CONTEXT=<context> ./check.sh <documents> <results>
```

`run.sh` makes one PDF/A file for each document and a report beside it. `check.sh` writes `measures.jsonl`, which compares each file with the expected words and page sizes, and `validation.txt` from [veraPDF](https://verapdf.org/). It prints the number of valid files and the name of each other one.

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
| `src/main.rs` | commands, and the way of a document through the engines |
| `src/viewer.rs` | PDFium: page pictures, text, places of words |
| `src/ocr.rs` | Tesseract: words, orientation |
| `src/picture.rs` | reading pictures, leveling, removal of dots |
| `src/keep.rs`, `src/fonts.rs` | which pages may stay as they are |
| `src/archive.rs` | the PDF/A file and the invisible text |
| `src/geometry.rs` | places on turned pages |
| `src/measure.rs` | comparison with the expected facts |

`profiles/` has two color profiles from [Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles) under CC0-1.0. The crates have permissive licenses. `libloading` is under ISC, which is not on the list of the project yet.

## Known limits

- Links, bookmarks and attachments are not carried over.
- A page with patterns, spot colors, inline pictures, JPEG 2000, a font that is not embedded, or a font of another kind than TrueType becomes a picture with 300 dpi.
- The modes `redo` and `force`, signed files and passwords are not covered.

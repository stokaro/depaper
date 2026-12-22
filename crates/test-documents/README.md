# Test documents

Synthetic documents for the tests of Depaper: digital PDFs, scans, pictures and two damaged files. The text is invented, so no test needs a real letter.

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

## Files that are not made by code

`fonts/` has two fonts of the [Liberation Fonts](https://github.com/liberationfonts/liberation-fonts) 2.1.5 under the SIL Open Font License 1.1, see `fonts/LICENSE`. They are only used here and are not a part of the program.

`files/page.heic` shows the same page as `page.png`. No library with a permissive license writes this format, so it was converted once on macOS 27.3, with `page.png` from this crate:

```sh
sips -s format tiff -m "/System/Library/ColorSync/Profiles/sRGB Profile.icc" page.png --out page.tiff
sips -s format heic -s formatOptions 50 page.tiff --out page.heic
```

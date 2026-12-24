# Where the code of our packages comes from

A package names its license in its description. That does not show whether its authors took code from a program under another license. This list has the places that somebody read, so that nobody has to read them again.

`cargo xtask licenses` searches the comments of all packages in the program `depaper`. It fails if a comment names a program under a copyleft license as the origin of code, or such a license itself, and the place is not in `READ` in [`src/origins.rs`](src/origins.rs). Read the place then. Add it to `READ` and to this list if the code is free to use, and do not use the package if it is not.

The check only reads what authors wrote. A package that says nothing passes, so look at a new package before you take it.

## Not used

| Package | Place | What it says |
| --- | --- | --- |
| `rust_h265` 0.5.0, through `heif-oxide` 0.4.0 | `src/sps.rs:147`, `src/residual_coding.rs:7` and 406, `src/inverse_transform.rs:4`, and others | The description says "MIT OR Apache-2.0". The comments say that parts are ported from FFmpeg, or mirror it line by line. FFmpeg is under the LGPL. `craft-heif` is in its place. |

## In the program

These are in `READ`.

| Package | Place | Judgment |
| --- | --- | --- |
| `getrandom` 0.2.17, 0.3.4 and 0.4.3 | `src/rdrand.rs:38`, `src/backends/rdrand.rs` | The idea of a self-test from Linux: read a few numbers, and stop if they are the same. A few lines of their own. |
| `libc` 0.2.191 | `src/new/glibc/sysdeps/unix/linux/bits/statvfs.rs:16` and 40 | The name of a field in a header of the system. |
| `libc` 0.2.191 | `src/unix/linux_like/mod.rs:1727` | How the numbers of `ioctl` calls are made. That is the interface of Linux. |

`heic-rs` 0.1.4 and `craft-heif` at c09cc994 have no such comment. The notice of `heic-rs` says that it was written from the specification, without code from decoders under the GPL or LGPL. Its tables name the tables and clauses of the specification. Other decoders appear only as programs whose pictures the tests compare.

## In other parts

The first search, on 2026-12-24, had wider words and all 785 packages of `Cargo.lock`, with those for office files, for tests and for other systems. These places were read too:

| Package | What it says | Judgment |
| --- | --- | --- |
| `arcforge-core` 0.2.0-dev | LZMS is a port of `wimlib`, which is under the LGPL. | Its author permitted the use under the MIT License on 2026-11-13. `THIRD_PARTY_NOTICES.md` there has it. |
| `arcforge-quantum` 0.2.0-dev | It names programs under the LGPL that it does not come from. | Fine. |
| `arcforge-rars` 0.13.3, `ppmd-rust` 1.5.0 | PPMd is a port from 7-Zip. | That part of 7-Zip is in the public domain. |
| `hayro-jpeg2000` 0.3.5 | A few lines are copied from OpenJPEG. | OpenJPEG has a BSD license. |
| `subsetter` 0.2.6 | It keeps the entries of a font that Ghostscript keeps. | Behavior, no code. |
| `skrifa`, `harfrust`, `rustybuzz` | Ports of FreeType and HarfBuzz. | Both have permissive licenses. |
| `pulldown-cmark` 0.13.6 | `src/utils.rs:5`: a function of a project under the GPL. | Its author permitted the use there. |
| `craft-image-codecs` at c09cc994 | A part is ported from mozjpeg. | Permissive, and the notice goes into the image. |
| `craft-audio` at c09cc994 | ALAC is ported from Apple's code. | Apache-2.0. FFmpeg is only there for comparisons. |
| `craft-pdf`, `craft-odf` at c09cc994 | They compare their answers with those of other programs. | Behavior, no code. |
| `craft-proof` at c09cc994 | Word lists under the GPL are left out. | Fine. |
| `hypher` 0.1.8, through `craft-text` at c7f3ca30 | The word breaks for Slovak are under the GPL. They are behind the feature `slovak`, which is off. | Fine without it. `deny.toml` refuses the feature. |
| `rustls-webpki` 0.103.17, `rustc-hash` 2.1.5 | A limit and a hash function from Mozilla. | One number, and a short formula. |
| `nix` 0.32.0, `r-efi`, `self_cell` 1.3.0 | A choice of licenses, one of them the GPL or LGPL. | Depaper uses the permissive one. |

## The web interface

The same search ran over the 28 npm packages that the web interface ships, on the same day. One place needed a repair: `pdfjs-dist` 6.5.438 brings version 1.07.4 of the font Liberation Sans, which is under the GNU GPL with exceptions. Version 2 of the font is under the SIL Open Font License. `@remix-run/route-pattern` 0.22.1 has a part of `punycode.js`, which is under the MIT License.

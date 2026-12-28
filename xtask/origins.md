# Where the code of our packages comes from

A package names its license in its description. That does not show whether its authors took code from a program under another license. This list has the places that somebody read, so that nobody has to read them again.

`cargo xtask licenses` searches the comments of all packages in the program `depaper`, and in the small Rust programs of the image. It fails if a comment names a program under a copyleft license as the origin of code, or such a license itself, and the place is not in `READ` in [`src/origins.rs`](src/origins.rs). Read the place then. Add it to `READ` and to this list if the code is free to use, and do not use the package if it is not.

The check only reads what authors wrote. A package that says nothing passes, so look at a new package before you take it.

## Not used

| Package | Place | What it says |
| --- | --- | --- |
| `rust_h265` 0.5.0, through `heif-oxide` 0.4.0 | `src/sps.rs:147`, `src/residual_coding.rs:7` and 406, `src/inverse_transform.rs:4`, and others | The description says "MIT OR Apache-2.0". The comments say that parts are ported from FFmpeg, or mirror it line by line. FFmpeg is under the LGPL. `craft-heif` is in its place. |

## In the program and the image

These are in `READ`.

| Package | Place | Judgment |
| --- | --- | --- |
| `getrandom` 0.2.17, 0.3.4 and 0.4.3 | `src/rdrand.rs:38`, `src/backends/rdrand.rs` | The idea of a self-test from Linux: read a few numbers, and stop if they are the same. A few lines of their own. |
| `libc` 0.2.191 | `src/new/glibc/sysdeps/unix/linux/bits/statvfs.rs:16` and 40 | The name of a field in a header of the system. |
| `libc` 0.2.191 | `src/unix/linux_like/mod.rs:1727` | How the numbers of `ioctl` calls are made. That is the interface of Linux. |
| `portable-atomic` 1.15.0, in the small programs only | `src/imp/interrupt/mod.rs:43` | No origin. The sentence compares the behavior with the one of Linux. |
| `arcforge-core` 0.2.0-dev | `src/archive/wim/codec/lzms/` | LZMS is a port of `wimlib`, which is under the LGPL. Its author permitted the use under the MIT License on 2026-11-13. `THIRD_PARTY_NOTICES.md` there has it. |
| `arcforge-core` 0.4.0-dev at c9c9daf | `src/archive/wim/set.rs:404–407` | The comment on the file name `base.wim` describes a delta image and its base image. The next line names the command that wrote the delta image. The two lines describe the input file format. |
| `craft-cms` at c09cc994 | `src/palette.rs` | No origin. `.gpl` is the ending of a file with colors. |
| `craft-odf` at d525cf0 | `src/text/import.rs:321`, `src/text/writer.rs:92`, and tests | No origin. The sentences are about styles of a document that are based on other styles, and about how LibreOffice shows them. One says that no test file comes from LibreOffice. |
| `craft-proof` at c09cc994 | `src/lib.rs:23`, `src/it/mod.rs:5` | The Italian word list under the GPL is not in the package. |
| `craft-rtf` at c09cc994 | `src/doc/tests.rs:1637` | No origin. A test about styles that are based on others. |
| `gridcraft-engine` at 75bd528 | `src/tests.rs:309` | No origin. A test about cells that a person copies from LibreOffice. |
| `pulldown-cmark` 0.13.6 | `src/utils.rs:5` | A function of a project under the GPL. Its author permitted the use there. |
| `subsetter` 0.2.6 | `src/cff/dict/top_dict.rs:67` | It keeps the entries of a font that Ghostscript keeps. Behavior, no code. |

### The crates of Uturis

`uturis-picture` and `uturis-base` at `374b7fdf` (including the SVG renderer) have no such comment. Both are by the owner of Depaper, under the MIT License. Their code comes from ArcForge and from Depaper. [`ORIGINS.md`](https://github.com/stokaro/uturis/blob/main/ORIGINS.md) there has the list. The rules of Depaper about paperless-ngx hold there too, see its [`AGENTS.md`](https://github.com/stokaro/uturis/blob/main/AGENTS.md).

### The decoder for HEIC pictures

`heic-rs` 0.1.4 and `craft-heif` at c09cc994 have no such comment. The notice of `heic-rs` says that it was written from the text of the specification. It names `rust_h265` and `scuffle-h265` as "consulted for cross-checking header syntax only, with no code copied". Because `rust_h265` has code from FFmpeg, `src/hevc` of `heic-rs` was compared on 2026-12-24 with `rust_h265` 0.5.0, and with the sources of FFmpeg 7.1 (LGPL), libde265 1.0.15 (LGPL) and HM 16.20 (BSD), the reference program of the standard.

Long parts that are the same are tables and formulas of the specification. The code of `heic-rs` for reference picture sets and for the inverse transform is written in another way than the one of `rust_h265`. These traits of `heic-rs` are also in other programs:

| Trait of `heic-rs` | FFmpeg | libde265 | HM |
| --- | --- | --- | --- |
| `cabac/engine.rs`: the value is shifted by 7 bits, and the missing bits count from -8 | another way (7.1) | the same | the same |
| `decode/residual_ctx.rs`, `read_remaining`: the border `prefix < 3` | the same (4.4, 6.1, 7.0, 7.1, 8.0 and master) | `prefix <= 3` | the same, with a constant for the 3 |
| the same function: `+ 3 - 1` in the formula | the same (4.4 to 8.0) | the same | the same, with the constant |
| the same function: a variable of its own for `prefix - 3` | the same | no | only in the branch for extended precision |
| `decode/residual_levels.rs`: the steps of `c1` | the same steps, and the condition in the same order. The name is `greater1_ctx`. | written in another way | the same name and steps, and the condition in another order |

`rust_h265` has the border, the variable and the steps of FFmpeg too.

Differences to FFmpeg: the table `SIG_PATTERN` in `residual_ctx.rs` begins with 2, as the formula of the specification gives it, and the one of FFmpeg has 1 there. `read_remaining` stops after 24 bits of the prefix, FFmpeg 7.1 after 31 and libde265 after 64.

None of this proves that code was copied from one of these programs, and none of it proves the opposite. In the other files of the list below no more such places were found. The first version of this comparison had a wrong border for FFmpeg, and a review found it. So the table has what was seen, and it can be incomplete.

The notice of HM is among the license texts of the image, from [`src/licenses/HM.txt`](src/licenses/HM.txt), because that costs nothing.

Read line by line: `cabac/{ctx,engine,tables}`, `decode/{ctu,tu,mode,refs,recon,residual,residual_ctx,residual_levels,sao_syn,sets,slice_data,state,geom}`, `filter/{mod,deblock,deblock_chroma,sao}`, `intra/{pred,smooth}`, `transform/{dct,dct_matrix,dequant}`, `ps/{rps,scaling,vui}` and `scan`. Compared only by names and by parts that are the same: `bits`, `nal`, `slice`, `picture`, `frame`, `error`, `transform/extent`, `decode/mod`, `intra/mod` and `ps/{sps,sps_parse,pps,ptl,vps}`. Not compared: the code outside `src/hevc`, and the tests.

## In other parts

The first search, on 2026-12-24, had wider words and all 785 packages of `Cargo.lock`, with those for office files, for tests and for other systems. These places were read too:

| Package | What it says | Judgment |
| --- | --- | --- |
| `arcforge-quantum` 0.2.0-dev | It names programs under the LGPL that it does not come from. | Fine. |
| `arcforge-rars` 0.13.3, `ppmd-rust` 1.5.0 | PPMd is a port from 7-Zip. | That part of 7-Zip is in the public domain. |
| `hayro-jpeg2000` 0.3.5 | A few lines are copied from OpenJPEG. | OpenJPEG has a BSD license. |
| `skrifa`, `harfrust`, `rustybuzz` | Ports of FreeType and HarfBuzz. | Both have permissive licenses. |
| `craft-image-codecs` at c09cc994 | A part is ported from mozjpeg. | Permissive, and the notice goes into the image. |
| `craft-audio` at c09cc994 | ALAC is ported from Apple's code. | Apache-2.0. FFmpeg is only there for comparisons. |
| `craft-pdf` at c09cc994 | It compares its answers with those of other programs. | Behavior, no code. |
| `hypher` 0.1.8, through `craft-text` at c7f3ca30 | The word breaks for Slovak are under the GPL. They are behind the feature `slovak`, which is off. | Fine without it. `deny.toml` refuses the feature. |
| `rustls-webpki` 0.103.17, `rustc-hash` 2.1.5 | A limit and a hash function from Mozilla. | One number, and a short formula. |
| `nix` 0.32.0, `r-efi`, `self_cell` 1.3.0 | A choice of licenses, one of them the GPL or LGPL. | Depaper uses the permissive one. |

## License files for macOS

The published crates `objc2` 0.6.5, `objc2-encode` 4.1.0 and `objc2-foundation` 0.3.2 omit the project license file. The three package revisions have the same [license statement](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md). The other two revisions are [8d214f5](https://github.com/madsmtm/objc2/blob/8d214f5477365ffcbcbb7de058c86ed9a518efb7/LICENSE.md) and [7b1abfd](https://github.com/madsmtm/objc2/blob/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/LICENSE.md).

The [notice](src/licenses/objc2.txt) includes that statement, including the authors' note about Apple SDKs, followed by the MIT terms it links to. The upstream file gives no separate copyright line.

## The web interface

The same search ran over the 28 npm packages that the web interface ships, on the same day. One place needed a repair: `pdfjs-dist` 6.5.438 brings version 1.07.4 of the font Liberation Sans, which is under the GNU GPL with exceptions. Version 2 of the font is under the SIL Open Font License, and the interface has that version in its place since #291. `@remix-run/route-pattern` 0.22.1 has a part of `punycode.js`, which is under the MIT License.

# Read and share the original file

The reader renamed the second PDF to “Signed copy” and selected the
original with the keyboard. The page kept that choice across a reload.
The menu identifies both files and offers deletion only for the later one.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 900 | ![The original selected in the version list](1440-light.png) | ![The version list in dark colors](1440-dark.png) |
| 390 × 844 | ![The same choice on a phone](390-light.png) | ![The phone view in dark colors](390-dark.png) |

Chromium 161.0.8219.4 on Linux arm64 against a running Depaper debug
server and a production web build. The server and web sources match
`3e4ebd20c`. Both files come from `crates/test-documents`, first
`text.pdf` and then `scan-gray.pdf`. The reader shared the first file.
A visitor without a session received the original bytes even after the
reader deleted the second version and added `form.pdf`.

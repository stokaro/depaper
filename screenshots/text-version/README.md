# Correct text while another file arrives

A reader adds a line to the inspection letter. Another upload becomes
the newest file with the same initial text. When the reader returns to
the page, the message explains which file will receive the correction.
The first PDF still has two pages. Pressing Ctrl+S saved the extra line
on the first file only. Separate reads of both versions confirmed this.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 900 | ![Text with the original PDF](1440-light.png) | ![Text with the original PDF in dark colors](1440-dark.png) |
| 390 × 844 | ![The warning and the edit](390-light.png) | ![The warning and the edit in dark colors](390-dark.png) |

Chromium 161.0.8219.4 on Linux arm64 against a running Depaper server
built from `ea9df5ae0`. The web build combines `99e44bbe9` and
`9b4121335` (tree `187dd4732`). The samples are the invented
`text.pdf` and `scan-gray.pdf` from `crates/test-documents`.
The test closed the import panel and returned to the content field.

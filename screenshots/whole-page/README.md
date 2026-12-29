# Fit a scanned page in the viewer

The keyboard selection **Whole page** shows the entire sheet. The scan is
the second version of a document. The test read the original and the
metadata, changed the title, ran recognition again and checked the new
preview response without reloading the document page.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 900 | ![The document and its full page](1440-light.png) | ![The same document in dark colors](1440-dark.png) |
| 390 × 844 | ![The full sheet below the controls](390-light.png) | ![The sheet on a dark background](390-dark.png) |

Firefox 162.0.1 on Linux arm64 with the production web build from
`d9ab12e66` and the Depaper server built from `ea9df5ae0`. The two
files are the invented `text.pdf` and `scan-gray.pdf`. The test measured
the canvas inside the viewer at each size and checked for horizontal
overflow.

# A document after its owner removes access

Robin changed the title of a heating inspection. The owner removed access
in a second session. After the server answered 404, Robin could still copy
the draft title. The page hid Save, Print and Download. When the owner
restored access, the same draft became editable again.

The desktop view keeps the PDF page that was already on screen. On a
phone the preview has its own tab. The warning leaves the title in view.

| Window | Light | Dark |
| --- | --- | --- |
| 1440 × 900 | ![Warning, draft title and previously loaded page](desktop-light.png) | ![Dark desktop with the draft and page](desktop-dark.png) |
| 390 × 844 | ![Warning and read-only title on a phone](phone-light.png) | ![Dark phone with the draft still in focus](phone-dark.png) |

These captures use Chromium 161.0.8219.4 on Linux ARM64, the web client
from `67ce5d86d` (the same changed files as `84eb7113a`) and a running
Depaper server from `78baeb9f0`. The accounts are invented. The letter
is the `text.pdf` sample from `crates/test-documents`.

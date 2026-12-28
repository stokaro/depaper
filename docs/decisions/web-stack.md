# The web interface stack

Issue: [#16](https://github.com/stokaro/depaper/issues/16). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

## Decision

The interface is one application in TypeScript that runs in the browser and uses only the public API. This is option A of the issue. The framework is React. The code is in [`web/`](../../web/README.md).

| Part | Choice | License |
| --- | --- | --- |
| Language | TypeScript 7 | Apache-2.0 |
| Framework | React 19 | MIT |
| Component base | React Aria Components 1.23 | Apache-2.0 |
| Addresses of pages | React Router 8 | MIT |
| Data from the server | TanStack Query 5 | MIT |
| Types of the API | openapi-typescript 7 and openapi-fetch 0.17 | MIT |
| PDF viewer | PDF.js 6 (`pdfjs-dist`, the build for older browsers, which contains core-js) with an own toolbar | Apache-2.0, core-js MIT |
| Translation format | Project Fluent, files with the ending `.ftl` | Apache-2.0 |
| Styles | CSS Modules and own design tokens, no style library | none |
| Font | Commissioner | OFL-1.1 |
| Font for PDF files that only name Helvetica or Arial | Liberation Sans 2.1.5, in place of the version 1 in PDF.js, which is under the GPL | OFL-1.1 |
| Build | Vite 8 | MIT |
| Unit tests | Vitest 5 | MIT |
| Browser tests | Playwright 1.66 with Chromium, Firefox and WebKit | Apache-2.0 |
| Accessibility check | IBM Equal Access checker engine 4 | Apache-2.0 |
| Format and lint | Biome 2.6 | MIT or Apache-2.0 |
| Packages | pnpm 12 | MIT |

`pnpm check` reads the license of each installed package and fails when one is not on the list. The build writes the license texts of everything that it contains.

## The options

**B, Rust through WebAssembly.** One language and shared types are worth a lot. But there is no component library with tested screen reader support for tables, date fields and choices, and the PDF viewer would still be a JavaScript library. Depaper would have to write and test these parts itself.

**C, pages from the server with small scripts.** The document list, the viewer, the page editor and live updates need so much code in the browser that a second application would grow next to the pages.

**A with another framework.** The issue asks for a framework other than Angular, which the reference uses. Vue with Reka UI and Svelte with Bits UI have permissive licenses too. They were compared by their documentation, not with a prototype. The component base decided: React Aria Components has the long table, selection, drag and drop with the keyboard, date fields, choices with search and languages from right to left in one library. With the others, the table and drag and drop come from further libraries, and their accessibility is then our work.

### Smaller choices

- **Fluent, not JSON files with plural keys.** #179 asks for one format for the interface and the server. Fluent has a library for JavaScript and one for Rust (`fluent-bundle`, Apache-2.0 or MIT), plural forms for all languages and texts that depend on a choice. MessageFormat 2 is the newer standard, but its Rust library is young.
- **The IBM checker, not axe-core.** axe-core is under MPL-2.0. The project accepts only permissive licenses for libraries, and the IBM engine checks the same standard, WCAG 2.2.
- **No `lightningcss`.** Vite uses it to make style sheets smaller. It is under MPL-2.0, so it is removed. The style sheets are a little larger.

### The preview of a file

Decided on 2026-12-23 with #57. A file comes from a stranger, and the page belongs to a user with a session. So nothing in a file may run or load anything.

- **PDF.js without its scripting, forms and editor.** Links open in a new tab that knows nothing of the interface. HTML and mail files have no preview. A picture stands in an `<img>` element, where a browser runs no script of an SVG file and loads nothing for it. With the viewer of the browser, the file belongs to that program: it can run scripts of a PDF, but in a place that cannot reach the page.
- **Depaper loads the parts of a PDF itself.** PDF.js can do that too, but when the connection breaks, it waits without end and tells nobody. `src/viewer/file-parts.ts` goes on at the same place, and says when the server is away.
- **Printing uses pictures of the pages.** PDF.js draws each page with 300 dots for an inch, or with 200 if there are more than 30 pages. They stand in a part of the page that only the printer sees, and `window.print()` opens the dialog. This needs no viewer in the browser, it works for protected files, and the policy needs no `blob:` frame. The tests check the pages up to the call of `window.print()`. The dialogs themselves need a person. The price: a PDF that somebody makes in the dialog has no text to select. The downloaded file has it. The other way, a hidden frame with the viewer of the browser, depends on that viewer, and most phones have none.
- **TIFF becomes a PDF in the browser.** Only Safari shows TIFF files. PDF knows the usual compressions of TIFF, also the ones of a fax, so `src/viewer/tiff.ts` copies the parts of the pictures into a PDF without unpacking them. The same viewer then shows and prints all pages. Two libraries were compared: `tiff` 7.1 (MIT) does not read fax compression, which most black and white scans have. `utif2` 4.1 (MIT) does, but nobody has worked on it since 2023. A rare kind of TIFF, such as one with floating point colors, has no preview. A document with an archive file does not need any of this, because its archive file is a PDF.

## How it carries the interface tasks

| Need | Carried by | State |
| --- | --- | --- |
| Bookmarked addresses, path prefix (#52) | React Router with the prefix from `<base href>` | built, planned pages say that they are planned |
| Document list as table and cards (#53) | table and list of React Aria, the server cuts the list into pages | built with three forms at every width, with a selection over all pages (#150) and changes of the selected documents (#155). Saved views (#101) and fields of the user (#99) are planned. |
| Filters (#54) | choices with search, state in the address | built for text, number and attributes. The menus for dates and owners are planned (#149), but such a filter in an address works. |
| Upload by dropping files (#55) | file button of React Aria, and the drag events of the window, because a file can be dropped on every page | built, asks the task list while there is no live connection |
| Document page with fields (#56) | form that sends only changed fields and keeps entries after an error | built, with the fields of the user (#157), the access (#171), the notes, the history, the file data and the duplicates (#160). The server does not send barcodes yet (#196). |
| Preview, search, text selection, printing (#57) | PDF.js, or the viewer of the browser if the user prefers it | built. Older versions of a document (#216) and removing a protection (#217) are planned. |
| Preferences (#58) | a store that saves single changes and keeps unknown keys | built, with the page for the settings (#163). It marks the settings whose function is planned. |
| Sign-in pages (#59) | plain HTML from the server with the same tokens, and Fluent files of its own in `crates/texts/locales`, together with the errors of the API | built in English and German, including sign-up and password forms (#75) and [OpenID Connect](../settings.md#openid-connect-settings) buttons (#77) |
| Page editor | pictures of the pages by PDF.js, order by drag and drop of React Aria | planned |
| Live updates | WebSocket that marks data in TanStack Query as old | built for the uploads, the lists, an open document, and the end of a change of many documents (#155). The rest is planned (#152). |
| Languages (#178, #179) | one Fluent file for each language, loaded only when needed. [translations.md](translations.md) has the decision about the languages. | English and German, one test language from right to left |
| Keys (#150) | one list of keys, and one place that listens | built for the frame, the list and the document. The key `/` comes with the search (#151). |

## The prototype

The interface began with it. It showed a list of 10,000 synthetic documents, a document form and a PDF preview with selectable text. The numbers of this section are from that time, except where the text names the real server. Pictures of the interface as it is now are in [`screenshots/web-interface`](../../screenshots/web-interface).

| Check | Result |
| --- | --- |
| Browser tests in Chromium, Firefox and WebKit, and in a phone window of WebKit | 123 passed |
| WCAG 2.2 check of the list, the form, the preview, an open choice and an open calendar, each light and dark, at 1440 and 390 pixels | no violation |
| Keyboard only: skip link, list, open a document, change a field, save | passed in the three browsers |
| Document page and list at 768, 1023 and 1024 pixels | nothing wider than the window, the preview at least 400 pixels wide |
| From right to left, at 1440 and 390 pixels | mirrored, nothing wider than the window |
| Browsers from the end of 2024: Chromium 131, Firefox 132, WebKit 18.2 | list, form, preview and search work, checked once by hand with a script |

An automated check finds only a part of the problems. [accessibility.md](../accessibility.md) has the rules, the checks, and the steps for a person with a screen reader before each release. Nobody has done these steps yet, and nobody has tried a real phone.

One rule of the checker is accepted for open choices and calendars: it reports the fields behind them, because it cannot see that Tab closes the list first. A test shows that Tab does so.

Times on a laptop (Apple silicon, Chromium 161, the middle one of five runs). The laptop was busy with other work, and an earlier measurement was up to two times faster. The synthetic server sent all 10,000 documents in one answer.

Firefox was several times slower than Chromium on the same laptop, also with a plain loop without a page, so its times say little and are not in the table. One thing was visible in both: a new order of the list blocked the page for too long, 0.7 seconds in Chromium and more than ten in Firefox. The list builds new rows for a new order and does not move the old ones. This takes less than half of the time.

| | Desktop | Desktop, processor slowed down 4 times | Phone window, slowed down 4 times |
| --- | ---: | ---: | ---: |
| First rows after opening the address | 520 ms | 1869 ms | 748 ms |
| End key, until the last row is visible | 113 ms | 527 ms | 194 ms |
| Table rows in the page | 34 | 34 | 17 |

With #53 the server cuts the list into pages, and these times became smaller. We measured the real server with SQLite, 100,000 documents and 5,000 tags, in a container on another computer that also had other work. A page had 100 documents, which is the most that the list offers. The time goes from the change of the address to the first picture with the new rows. It is the longest one of three changes: by title, by correspondent, and to page 1,000.

| | Table | Small cards | Large cards |
| --- | ---: | ---: | ---: |
| Chromium | 494 ms | 727 ms | 521 ms |
| Firefox | 1237 ms | 880 ms | 797 ms |
| WebKit | 1031 ms | 915 ms | 801 ms |

On 2026-12-23 we measured the finished interface of #53 again on the same computer. These changes took 0.6 to 1.4 seconds at a load of 6 to 8, and up to 2.3 seconds at a load of about 20. We do not know how much of the difference to the table comes from the load.

The menu with 5,000 tags opened in 0.6 seconds at most.

The finished files are 6.4 MB, and about half of them are fonts, character tables and decoders that PDF.js loads only for documents that need them. The start and the list need about 0.3 MB of compressed scripts, the preview about 0.3 MB more. The build stops when a part becomes larger than its limit in `web/vite.config.ts`.

## Consequences

- The project has a second tool chain: Node.js 24 and pnpm. Node.js is needed to build, not to run Depaper.
- The server changes `index.html` when it delivers it. [web/README.md](../../web/README.md#how-the-server-delivers-the-interface) explains what it does.
- Browsers from the last two years work. The normal build of PDF.js does not: it failed in Chromium 131. So the viewer uses the build for older browsers, which is about 0.15 MB larger before compression. CI tests only the current browsers, so an update of PDF.js or of the build target needs a test in older ones.
- An update of React Aria or PDF.js can change behavior. The browser tests cover the parts that we use.
- Sharing with later applications for desktop and phone is possible for the API types and the catalogs. Nothing is prepared for it.

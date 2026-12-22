# The web interface of Depaper

The interface is TypeScript with React. It is one application that is loaded once and talks to the HTTP API. [The decision record](../docs/decisions/web-stack.md) explains the choice of the libraries.

It is a start, not a product. It shows the document list, one document with its fields, and the PDF preview. The Depaper server has no functions for documents yet and does not deliver these files, so everything here runs against synthetic documents from `dev/`.

## Work on it

You need Node.js 24.12 or later and [pnpm](https://pnpm.io) in the version that `package.json` names.

```sh
cd web
pnpm install
pnpm dev                       # http://localhost:5173 with 10,000 synthetic documents
pnpm check                     # format, lint, types, generated files, translations, licenses, unit tests
pnpm exec playwright install   # once, downloads the browsers
pnpm e2e                       # browser and accessibility tests
```

`pnpm format` repairs the format. The interface takes the language of the browser. To see another one, start it with `VITE_LANGUAGE=de pnpm dev`. Two languages exist for the work only: `ar-XB` shows the interface from right to left, and `en-XA` makes texts stand out that are not in the catalog.

| Folder             | Content                                                             |
| ------------------ | ------------------------------------------------------------------- |
| `src/`             | the interface                                                       |
| `locales/`         | the texts, one Fluent file for each language                        |
| `api/openapi.yaml` | the part of the API that the interface uses                         |
| `dev/`             | the synthetic archive, a synthetic API and a small server for tests |
| `e2e/`             | browser and accessibility tests                                     |
| `scripts/`         | generated files and checks                                          |

## Rules

- The colors, sizes and fonts are in `src/styles/tokens.css`. Use them, not own values. The yellow of a manila folder has one meaning: here you are. Petrol means that something can be pressed.
- Use logical CSS properties such as `margin-inline-start`, never `left` and `right`. Languages from right to left then need no second style sheet.
- Take fields, menus, lists and dialogs from React Aria Components. They bring the keyboard and the names for screen readers.
- Each text comes from `locales/en.ftl`. `pnpm generate` turns the file into types, so an unknown name or a missing value does not compile.
- `src/api/schema.ts` is generated from `api/openapi.yaml`. When #25 delivers the description of the real API, that one takes its place.

### A new language

Copy `locales/en.ftl` to `locales/<code>.ftl` and translate the texts. `pnpm check` names texts that are unknown or have a wrong placeholder. A text that is missing appears in English. A language is loaded only when a user needs it.

## What the server has to do

`pnpm build` writes the interface to `dist/`. All addresses in it are relative, so that one build works under each path prefix. The server that delivers the files has these duties, see #23, #31 and #52. `dev/server.ts` does the same for the tests, except for the caching.

- Answer each address of the interface that is no file and does not belong to the API with `index.html`. A missing file below `assets/` gets the status 404, so that somebody notices it.
- Replace `<base href="/">` in `index.html` with the path prefix, for example `<base href="/paperless/">`.
- Put a new random nonce into `<meta property="csp-nonce" content="">` for each answer, and the same nonce into the content security policy. React Aria needs it for one style element. The policy is in `dev/server.ts`. It blocks all frames, which #57 changes for the viewer of the browser.
- Let browsers keep the files below `assets/` for a long time, because their names change with their content. `index.html` must be checked each time.

`dist/licenses/` has the license texts of everything that is part of the build. It must stay in each package of Depaper.

## Dependencies

`pnpm check` refuses a package whose license is not on the list in `scripts/check-licenses.ts`. Two settings need an explanation:

- `lightningcss` is removed in `pnpm-workspace.yaml`. Its license is MPL-2.0, and Vite works without it.
- `openapi-typescript` gets an own TypeScript 5 in `.pnpmfile.cjs`, because it does not work with TypeScript 7 yet.

## Screenshots

`pnpm screenshots` builds the interface and writes the pictures in `../screenshots/web-interface/`. Take new ones when a change is visible.

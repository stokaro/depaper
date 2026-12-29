# Accessibility

People who do not use a mouse, use a screen reader, enlarge the text or need a strong contrast can do everything in the web interface. The goal is level AA of [WCAG 2.2](https://www.w3.org/TR/WCAG22/). This page has the rules for everybody who changes the interface, and says how they are checked.

## Rules

### Keyboard

- Every function works with the keyboard, in the order in which the page is read. The focus is always visible, and nothing covers it.
- What works by dragging has a second way with buttons or a menu.
- A title of a column that sorts is a control, and says the present order.
- Menus, fields with choices and dialogs come from `web/src/parts/`. They follow the known patterns: arrows, Enter, Escape. A dialog keeps the focus and gives it back.
- When the control with the focus goes away, another one gets it. Otherwise the keyboard begins again at the top of the page. [web/README.md](../web/README.md#a-form) names the parts that do this.
- Keys of a page use [`useKeys()`](../web/README.md#keys). They do nothing while the user types, and the user can switch off single letters.

### Screen reader

- **Each control has a name that is unique in its place.** A button in a row has the name of the row in it: "Delete the tag Insurance", not "Delete". Two controls may have the same name only if they do the same, or if they are in groups or regions with different names. A button that switches something on and off says so with `aria-pressed`.
- Headings, landmarks, tables and lists use the elements that HTML has for them. Each page has one `h1`, and the title of the window begins with it.
- A message, the end of a background task and an error in a form are read out, and the focus stays where it is. Use `notify()`, `Message` or `role="status"`. A list that loads again every few seconds is not read out. A notification that says how far something is has a `LiveText`, and only a few of its steps are read out.
- A state is never shown by a color alone. Add a sign or a word.
- What a user has written stands in `UserText`, in `<bdi>` or in an element with `dir="auto"`.

### Sight

- Text has a contrast of 4.5 to 1. Large text and the borders of controls have 3 to 1. This holds in both modes, and with every theme color. Use the tokens in `web/src/styles/tokens.css`.
- In the high contrast mode of the system, all backgrounds have one color. Give a sign or a chosen control its own colors in `@media (forced-colors: active)`.
- With text of twice the size and in a window of 320 pixels, nothing is cut off and nothing scrolls sideways. Only a wide table scrolls, in its own area.
- A control has at least 24 pixels in each direction. With a finger, the main buttons have 44: use `--control`. The text in a field has at least 16 pixels there, because Safari on a phone enlarges the page otherwise. A text field fills its box, so that a tap beside the text begins to type too. `lowFields` in `web/e2e/rules.ts` looks for others.
- Animations take their time from `--quick` or `--pulse`. Both are 0 if the system asks for less motion.
- What appears under the pointer also appears with the focus and with a finger.

### Time

- A message with an action stays, and it is in the list behind the bell.
- If a button waits before it can be used, the text says how long.

## Automatic checks

`web/e2e/accessibility.spec.ts` checks the pages in light and dark, at 1440 and 390 pixels. `pnpm e2e --project=accessibility` runs it, and a problem fails the build.

- **A new page is checked by itself.** The addresses come from `web/src/pages/table.ts` and `web/src/pages/router.tsx`. All planned pages look the same, so one of them stands for all.
- **A new dialog must have an entry** under `dialogs` in `web/e2e/views.ts`, which says how a user opens it. A test reads the code and compares. A dialog of React Aria in a popover needs an entry under `popovers` instead, with the name of the view that opens it.
- Add other states of a page to `views` in the same file, for example an open menu or a list with selected rows.

| Check | How |
| --- | --- |
| Rules of WCAG 2.2, A and AA | the checker of IBM Equal Access |
| Names that are not unique, controls that are too small | `web/e2e/rules.ts` |
| One heading, title of the window, link to the content | for each address |
| Visible focus | Tab goes through each page |
| 320 pixels, zoom of 200 percent, text of 200 percent | nothing is wider than the window |
| Texts that are not in the catalog | pages, views and dialogs in the test language `en-XA` |
| Texts that are cut off, also by a part around them | the same, and in German at 320 pixels |
| High contrast mode | a selected row and the chosen form of the list |
| Right to left | in the test language `ar-XB` |
| Focus after a dialog | for each dialog |
| Theme colors `#ffff00` and `#000033` | contrast on the list, a document and all common parts |
| The way of a document with the keyboard only | `web/proxies/editing.spec.ts`, with the real server |

A finding that is accepted needs a reason in `views.ts`. There are three at the moment. All of them come from the way in which React Aria marks a table, its boxes and an open list.

## Check by a person

A program finds only a part of the problems. **Before each release, a person goes through the interface with a screen reader.** Use NVDA with Firefox or VoiceOver with Safari, without looking at the screen. Record the result here.

1. Sign in. Upload a file, and wait until it is imported. Is the end read out?
2. Find the document with the search and with a filter by a tag. Is the number of documents read out?
3. Go through the table. Does each control say which document it belongs to? Is the order of the list clear?
4. Open the document. Change the title, the date and a tag, and save. Type a wrong date. Is the reason read out?
5. Add a custom field for an amount and one for a link to another document, and fill both. Take a tag away with Backspace. Is it read out what came and what went?
6. Open "Owner and access", and give another user the right to see the document. Is it clear which list a name belongs to?
7. Select two documents. Is the number of selected documents read out?
8. Open the settings. Change the language and the theme color, and save. Is it read out that they are saved? Go to another part with a change that is not saved. Open and close the list of keys.
9. Delete the document.

Append one row for each run, including failed attempts. Use plain text in each
cell. Enter the UTC date (`YYYY-MM-DD`), the exact tag including its `v`, the
tester's name or handle, `NVDA with Firefox` or `VoiceOver with Safari`, and
`Passed` or `Failed`. A pass means that the person completed all nine steps.
After a failure, fix the problem and record a new run below it. Keep the table
together at the end of this guide.

Before tagging, run `cargo xtask release-check <tag>` with the proposed tag.
It must match the workspace version in `Cargo.toml`, and the last result for
that version must be a pass. An empty table means no check has been recorded.
The [release workflow](../.github/workflows/release.yml) runs the same check
on tags starting with `v`. It only reports the result. Future publishing jobs
must depend on its `screen-reader` job.

| Date | Version | Person | Screen reader and browser | Result |
| --- | --- | --- | --- | --- |

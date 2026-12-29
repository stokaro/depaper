# The web interface of Depaper

The interface is TypeScript with React. It is one application that is loaded once and talks to the HTTP API. [The decision record](../docs/decisions/web-stack.md) explains the choice of the libraries.

It has the frame around all pages: navigation, user menu, notifications, preferences and messages. Every address of paperless-ngx has a page, but most of them only say that their function is planned, and link to its task. Built are the document list with its filters, the page of a document with its fields, the [suggestions](#suggestions) for them, its custom fields, its shared access, its text, its file, its notes and its history, the lists of labels, custom fields and share links, the trash, the background tasks, the users and groups, the mail accounts with their rules, the workflows, the log files, and the settings of a user.

## Work on it

You need Node.js 24.12 or later and [pnpm](https://pnpm.io) in the version that `package.json` names.

```sh
cd web
pnpm install
pnpm dev                       # http://localhost:5173 with 12,000 synthetic documents
pnpm check                     # format, lint, types, generated files, translations, licenses, unit tests
pnpm exec playwright install   # once, downloads the browsers
pnpm e2e                       # browser and accessibility tests, on the port of DEPAPER_E2E_PORT or 4321
pnpm texts                     # how much of each language is translated
```

`pnpm format` repairs the format. The interface takes the language of the browser. To see another one, start it with `VITE_LANGUAGE=de pnpm dev`. Two languages exist for the work only: `ar-XB` shows the interface from right to left, and `en-XA` makes texts stand out that are not in the catalog.

| Folder     | Content                                                                                  |
| ---------- | ---------------------------------------------------------------------------------------- |
| `src/`     | the interface                                                                            |
| `locales/` | the texts, one Fluent file for each language                                             |
| `api/`     | the description of the API that the server writes, and what the server does not have yet |
| `dev/`     | the synthetic archive, a synthetic API and a small server for tests                      |
| `e2e/`     | browser and accessibility tests                                                          |
| `proxies/` | browser tests with the real server                                                       |
| `scripts/` | generated files and checks                                                               |

## Rules

- The colors, sizes and fonts are in `src/styles/tokens.css`. Use them, not own values. The yellow of a manila folder has one meaning: here you are. The color of the tokens `--press…` means that something can be pressed. It is petrol, or the color that the user has chosen.
- Use logical CSS properties such as `margin-inline-start`, never `left` and `right`. Languages from right to left then need no second style sheet.
- Take buttons, fields, menus, dialogs, messages, tables and empty states from `src/parts/`. `pnpm dev` shows all of them at `/parts`. They are built on React Aria Components, which brings the keyboard and the names for screen readers. A new common part also gets a place on this page, because the accessibility tests run there.
- Show titles and names from the archive with `UserText` or in `<bdi>`. They can run in the other direction than the page.
- Animations take their time from `--quick` or `--pulse`. Both are 0 for a user who does not want movements.
- Things that only stand below each other have margins, not a grid. Safari measures a grid several times for each grid around it. With six of them, each change on the settings page took more than a second there, and in no other browser.
- Each text comes from the [catalog](#texts-dates-and-numbers), and so does each form of a date or a number.
- Each page follows the [rules for accessibility](../docs/accessibility.md). The tests look at every page of `src/pages/table.ts` by themselves.
- `src/api/schema.ts` and `src/api/parameters.ts` are generated from `api/description.json`. A test of the server compares this file with the description at `/api/schema/`. After a change of the API, run `DEPAPER_UPDATE_DESCRIPTION=1 cargo test -p depaper-http --test description` and then `pnpm generate`.

### Texts, dates and numbers

```tsx
const { text } = useLanguage();
const { day, time, number } = useFormats();
<p>{text('import-done', { name, count: number(files) })}</p>;
```

**A text** has an entry in `locales/en.ftl` and a name for its meaning, not for its words. Write a comment above it when the place or a placeholder is not clear: translators see only this file. `pnpm generate` turns the file into types, so an unknown name or a missing value does not compile. `pnpm check` finds texts directly in the code, also a single word in a variable, entries that nobody uses, and wrong placeholders. The comments are not in the build.

**The texts of a page load with the page.** The build cuts each catalog into the texts of the start and those of each file that somebody loads with `import()`, for example a page or a dialog. It finds them by itself: a file needs the texts that it names, and those of the files that it imports (`scripts/text-parts.ts`). The `import()` then waits for the script and for its texts. So a page never appears without its texts, and texts that do not arrive are the same failure as a script that does not arrive. `LaterPart`, `LaterDialog` and the router have the message for both. While developing, all texts are in the start.

- Write the name of a text in quotes. ``text(`order-${direction}`)`` works too, because the build finds all names of this form. A name that only the browser can know does not pass `pnpm check`. The check does not see through a variable with a cast, such as `text(name as 'title-trash')`, so each value of this variable must stand in quotes in the code. An `import()` needs a fixed name for the same reason.
- Never put a sentence together from parts. Another language has another order. Use one text with placeholders.
- A text with a number gets the number itself, `{ count: 3 }`. Fluent then chooses the plural and writes the number in the way of the user.
- A text from the server comes in the language of the user already, because the first answer of the server also sets the cookie with the language. Do not translate it again.
- A new meaning of a text makes the translations wrong. Mark them with `pnpm texts changed <name>` before the commit. [translations.md](../docs/translations.md) has the details, and everything that a translator needs, also for a new language.

**A date or a number** never goes to `Intl` directly. `useFormats()` knows the language, the separate language for dates, and the length that the user has chosen (#178):

| Function                             | For                                                                                                                           | Example              |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------- | -------------------- |
| `day('2026-03-09')`                  | a day without a time, such as the date of a document. It is the same day in every time zone.                                  | Mar 9, 2026          |
| `dayOf(moment)`, `time(moment)`      | a moment, in the time zone of the browser                                                                                     | Mar 9, 2026, 4:05 PM |
| `ago(moment)`                        | how long ago it was. Show it with the part `When`, which also has the exact time for a pointer, a finger and a screen reader. | 3 days ago           |
| `month(3)`                           | the name of a month                                                                                                           | March                |
| `number(12345.6)`, `fileSize(bytes)` | numbers                                                                                                                       | 12,345.6 and 1.5 MB  |

The user types a date in `DateField`. It takes short forms such as `9.3.24`, and shows the form of the language in the empty field. 03/04 is a different day in different countries, so a typed date also stands below the field in words, before anything is saved. When another tab changes the language, the typed text keeps the form in which it began. `LanguageFields` in `src/preferences/` has the choice of the language, for the dialog in the user menu and for the settings page.

The language can change without a new load of the page. So read texts and formats while a component renders, and never keep them in a variable of a module. Code outside of React calls `useApp().language.current()` when it needs a text.

### Keys

`useKeys(name, keys)` from `src/keys/use-keys.ts` gives a page its keys. The list that opens with `?` shows them under `name`:

```tsx
useKeys(text('title-documents'), [
  { key: 'Mod+Forward', meaning: text('next-page'), run: () => goTo(page + 1) },
  may(myself, 'view_tag') && { key: 't', meaning: text('open-tags'), run: openTags },
]);
```

- `Mod` is Ctrl, and Cmd on a Mac. `Forward` and `Back` are the arrows, in the direction of reading.
- The common part decides when a key counts: not in a field or a list box with the focus, not behind a dialog, an open menu or open choices, and not while another page loads. A letter that comes quickly after a typed one is text too, because the field can go away while somebody types. Only a letter with `Mod` works in a field too. So a page never listens for keys itself. The arrows, Enter and Escape inside of a control belong to the control.
- Leave out a key that the user has no right for. `run` checks whether there is something to do.
- Something that is open and takes Escape for itself needs a role such as `dialog` or `menu`, or the attribute `data-takes-escape`.
- A user can switch off all keys without `Mod`, except Escape. So each action needs another way too.

### A selection

`useSelection()` in `src/documents/selection/` keeps the documents that the user has chosen. They stay when the user opens another page of the list, another form or a document.

- `chosen` is `{ isAll, ids }`. With `isAll`, everything that matches the filter is chosen, and `ids` are the ones that the user has taken out. Nobody needs all IDs for that, so a click in a long list costs nothing. An action loads them, see [below](#changes-of-many-documents).
- After a change of the filter or of a document, the page asks the server which of the chosen documents still match. **An action must wait for `isReady`.** Clicks during the question are not lost. The rows of the last answer stay while the next page or order loads, and clicks on them count too.
- **A whole list without a document is no choice any more.** Otherwise the next document that comes into the list would be chosen without a click, for example after another tab has deleted all others.
- The table or the list of cards gets `keys` and gives its changes to `onKeys`. `keys` can be the object that React Aria has given before, because it also knows where a range with Shift begins. A range reaches only over the rows of one page.
- The first click must not move the rows, or the second click of a double click hits another document. So the number of chosen documents stands in the place of the number of documents. The actions on a selection take the place of the filters, and have the same height.

### Changes of many documents

`src/documents/bulk/` changes the selected documents with `POST /api/documents/bulk_edit/`. [Many documents at once](../docs/documents.md#many-documents-at-once) describes what the server does.

- **The menus only make a plan.** `plan.ts` knows what a click does to an entry that all, some or none of the documents have, and what an added or a removed tag does to the tags above and below it. Its rules are the ones of the server, so the menu shows the result before anything is sent. `effectOf()` in `change.ts` compares the plan with what the documents have now, and the request and the sentences of the question both come from its result. So nobody confirms something that the question does not say. Without the present state of exactly these documents, nothing is applied: the menu says why, and the plan stays. If the plan changes nothing any more, there is no question.
- **Each change goes through `useSending()`.** It keeps the documents that the question was about: a later click in the list does not change them.
- **What changes is what the question was about, and never only the same number.** For a whole list, the page asks for the IDs when the question opens, and the button waits for them. If the list on the screen was older, the question says so at once. At the click, `startWork()` in `request.ts` asks for the number of documents and the newest change. Only if one of them is different, it asks for the IDs again and compares. If other documents are in the list, the question comes back and names what is new and what is gone. The request always names each document, so no other one can come in between, and "Undo" knows what to bring back. Without a question, the page can only compare the number that the user has seen. If it refuses an action of the menu "Actions" because somebody has deleted or hidden a document, the dialog names it and goes on with the others. A dialog that is closed during the request leaves the result to a notification. After a lost answer, nobody knows whether the server has made the change, so no text says that nothing has changed.
- **A double click presses a button once.** Its second click would hit what has come in the place of the button, close the question or take a document out of the selection. Where a click opens or closes a dialog, `ignoreSecondClick()` makes the second one do nothing. It compares the times of the events, because a busy page gets the second click late.
- **The answer only says that the work has begun.** `operations.ts` waits for the message `bulk_operation_status`, which can be faster than the answer. After half a second, a notification says that the server is at work, and the result takes its place. If the page has to ask for a part of the result first, the notification stays until then. Without the live connection, it asks for the task. A user without the right to see tasks learns that the result is not known.
- **The bar never gets a second line**, because the rows below would move. If the buttons do not fit, one button with a menu has all of them. The filters keep their place behind the bar, and nobody can reach them there.
- **A button says why it does nothing.** `RefusableButton` can have the focus, and its reason belongs to its description. The page knows only the documents that it shows, so the server can still refuse a change, and the dialog has its reason then.
- `bulk_edit.confirmation_dialogs` and `bulk_edit.apply_on_close` count for the menus. The dialogs of the menu "Actions" always appear.

The menu "Actions" has the download, a share link for the selection, the access, [sending by e-mail](#documents-in-an-e-mail), the two operations that make new PDF files (`rotate/` and `merge/`), reading again, running a workflow, reading form fields and deleting. The server tells the client which actions it supports.

"Read form fields" uses matching templates unless you choose a template to run once. It can replace values on the main document. A selection uses the newest file of each document. On a document page, you can pick an older version. The dialog asks before using a saved document with unsaved edits. See [OCR templates](../docs/imports.md#ocr-templates).

- **An entry that cannot work has its reason above the entries**, before the user has chosen anything in a dialog. For example, the server makes at most 10,000 new files for one request.
- **The end of the operation is not the end of the work.** The new files then wait for their import, and the list of the uploads shows them. What the operation left out is only in the result of its task, so `useSending()` asks for it. Old documents that stay after all are in the result of the last import, `originals_kept`, and the uploads tell about them with a notification. A user without the right to see tasks gets neither.
- **A number in the last notification is a promise**, because a user can delete the old documents after it. So it is there only when the page knows what was left out. Without the result of the task, the notification has no number and asks the user to look at the new document first.
- **What a turn could not do is only in a sentence of the server.** `failuresIn()` in `pages.ts` reads the numbers of the documents from it, so that the user sees titles and reasons in the right language. Any other sentence is shown as it is. A list in the result of the task would replace this (#407).
- **The browser saves the files of a download, and no script does.** `download.ts` sends a form into a frame that nobody sees. A script would keep the whole ZIP file in the memory, and that can be some GB. A file does not appear in the frame, but an error does, and the page reads its reason there. An attachment gives the frame no load event. The page sets a marker cookie for a random `download_id`. The server clears it when the response starts. After the page notices this, it leaves the frame in place for one more check interval (500 milliseconds) to let the browser take over the attachment. This also lets the page clean up after a long pause in the background. The page cannot tell when the transfer finishes or which files the archive contains. So the dialog names `missing-files.txt`. The CSRF token is a field of the form, see [the server part](../docs/documents.md#the-files-of-many-documents).
- **Without the right to change documents,** the bar can still offer downloads, sharing and email according to the user’s permissions.
- **The order of the selection is the order of the pages.** The selection keeps the order of the clicks, also when it is compared with a changed list. In the dialog, a row can be dragged, and it has two buttons for the keyboard.
- **A deletion turns "the whole list" into its documents**, right before the request. Otherwise a document that comes into the list later would be selected without a click, also after a lost answer or when only a part was deleted.
- **"Undo" is `restore()` in `src/trash/undo.ts`.** The server refuses a whole portion because of one document that is not in the trash any more. So `bringBack()` looks again what is left after each failure, goes on with that, and says how many are back. The trash does one thing at a time, so a second "Undo" waits. After a second, a notification says how far it is. The work ends with the tab, so the browser asks before it closes. After that, "Restore all" in the trash is the way back. The server gets a task for this with #441.

Reading again has two ends. The task of the request only makes a task for each document, and these can take hours:

- **`readings.ts` follows the tasks of the documents.** Nothing links them with the request. So it asks for all tasks of the kind `reprocess_document` that the server added while the task of the request ran. If their number is another one, somebody else has started readings at the same moment, and the page says that it does not know the end. The same is true for a user without the right to see tasks.
- **A notification says how far it is.** Its text is a `LiveText`, so it changes in its place. A screen reader hears the beginning, the end and three steps between them, because the work can take hours. It stays in the list behind the bell after the user has closed the popup, and the result takes its place. After a reload, the page does not know about the readings any more. The page with the tasks (#173) will show them.
- **`modified` does not change** when a document is read again, so an open page would not hear of the new text. `followReadings()` loads it at the end.
- **Nobody can stop the readings yet** (#422). The question says so.

### Documents in an e-mail

`src/documents/mail-dialog.tsx` sends documents with [`POST /api/documents/email/`](../docs/documents.md#send-documents-by-mail). The menu "Actions" of the list opens it for the selection, and the one of a document for this document. Both have the entry only if `email_enabled` in `/api/ui_settings/` is true.

- **Nobody can take a mail back.** So Enter in a field does not send, a double click is one mail, and the request names each document that the question was about.
- **The dialog shows the first ten titles** (`chosen-titles.tsx`), so that a wrong document in the selection is seen before it is too late.
- **The dialog stays open until the server has answered,** with all entries. The user can close it before that, and a notice says how it has ended.
- **After a lost answer, nobody knows whether the mail has left.** The dialog warns that another attempt can send a second copy. A history entry can confirm a send, but it can also arrive late or be missing.
- The archive versions leave if each document has one. Otherwise the originals leave, and the switch does nothing. If the page cannot check every file, the user can retry the check without losing the message. Send stays disabled until the check succeeds.
- A mail does not change a document, so `modified` stays the same. That is why the dialog loads the history of open pages again.
- The limits of the server are in its answers. Only the number of documents is known before (`mostMailed`), so that nobody writes a mail for nothing.

### Saved views

`src/views/` has the page of a saved view. It is the document list with another place. [Saved views](../docs/saved-views.md) describes what a view is.

- **`rules.ts` is the only place that knows the numbers of the rules.** `readRules()` makes the filters of the list, and `writeRules()` the rules. A new filter of the list needs an entry in `types` if a rule has it.
- **The address has the whole state.** `/view/5` is the saved state. After a change, the filters, the order, the form and the columns stand in the address, and `changed` with a fingerprint of the saved state at the first change. A save compares it with the server, so the change of somebody else is not covered without a word. When the state is the saved one again, the address is short again. `state.ts` compares the two, and `listOf()` is what a document remembers of the list.
- **The list gets its place as a value.** `ListPlace` has the address and the way to change it. So a part of the list never uses `useSearchParams()` itself, and the form comes from `useDisplay()`, which knows the view around it.
- **`useUnsavedView()` asks before the user leaves a changed view**, also on the page of a document that was opened from it. The way to a document and back needs no question.
- **`useShownViews()` gives the views of the sidebar and the dashboard.** The lists of a user can have IDs of views that are gone. They are left out, and the next save removes them.
- **The numbers in the navigation must cost little.** `numbers.ts` has the rules without React, and `use-numbers.ts` asks. All views are one request, and it comes when the page has its own data. If the time of the server is over before all of them are counted, the next request follows at once with the rest. After a change of documents, `loader()` with `seldom` waits ten times as long as the last answer took, and 5 seconds at least. A hidden tab, the closed menu of a phone and the switched-off preference ask nothing. Without the live connection, the page asks once a minute.
- **A number that can be wrong goes away.** This is so after a failure, and for a view that got `null` although the server had time for it. Such a view is asked alone, five minutes later, and the others do not wait for it. The page of a view tells its own number with `tellNumber()`.
- `pictures.ts` has a picture for each name of the contract. A test compares the names with the description of the API.

`manage-page.tsx` is the page with all views. The user changes many of them and saves once:

- **`manage.ts` has the rules without React**: a `Draft` of `src/documents/draft.ts` for each changed view, and the places in the sidebar and on the dashboard. A field that gets its stored value back is no change.
- **`useViewsForm()` keeps everything for the whole page**, so a change stays when another page of the list opens. It saves one view after the other, and keeps the reason for each one that fails.
- **A card draws only when something of its own has changed.** A page has up to 25 cards with about 30 fields each. So `ViewCard` gets its draft and three functions that stay the same, and not the whole form.
- **`ColumnsField` has a selection that is always empty.** Only the action of an entry moves it to the other group. With an action and without a selection, React Aria 1.23 begins to drag the field after a click that comes from the keyboard or hits its middle.
- **`OrderList`** from `src/parts/order-list.tsx` is the list for every order that a user makes: by dragging, and with two buttons for each entry. The dialogs for joining documents and for the navigation have it too.

### The dashboard

`src/dashboard/` is the first page after the sign-in. It shows the saved views that the user has put there, each one in a block with its first documents.

- **A block that waits moves nothing.** `places.ts` keeps the last height of each block in the browser, and the block has this height until its documents are there. In the first visit, it is a guess from the number of documents.
- **A block shows its documents only with the names of their tags,** because a row can get higher with them. After one second it shows them without. Blocks that appear in the same moment have the height of their documents. One that appears after one below it, or without the names, keeps the height that it had while it was waiting, and scrolls inside if that is too small. `showing()` in `places.ts` decides this.
- **The blocks load seldom.** After a message about a change, all of them load once, and then not before ten times the time that this took. A tab in the background asks nothing. The rule is the one of the numbers in the navigation.
- **A block that fails says so itself.** Its question and the ones for the names have the mark `unnoticed`, so that no message above the page moves the others. The message about missing names stands below all blocks.
- **The numbers of the archive** (`statistics.tsx`) are the last part of the page. They ask for `GET /api/statistics/` when each view has its answer, so they never slow a view down. If they fail, their own place says so.
- A document that opens from a block remembers the list of the view as it is saved. The usual form and columns of a block are no change of the view.
- The blocks move with a mouse at their handle (`use-drag.ts`), and with two buttons for the keyboard and for a finger.

### A new page

`src/pages/table.ts` has all addresses, with the rights that they need and the task of a planned page. The navigation, the guards and the redirects of older addresses come from this table, and so do the entries that a user can hide (`hideable()`).

1. Remove `planned` from the entry of the page.
2. Add the page to `ready` in `src/pages/router.tsx`, with `lazy`, so that nobody loads it who does not open it. The name there is the whole address, for example `attributes/tags`. The interface does not start with a name that is wrong or missing.
3. Begin the page with `Page` from `src/parts/page.tsx`. It sets the heading and the name of the browser tab.
4. Give the parts of a page to `Tabs` from `src/parts/tabs.tsx`, one link for each. On a phone, they stand in one line that scrolls sideways, and the open one is in sight.
5. Run `pnpm e2e --project=accessibility -g <address>`. The page is there without more work. Add its other states and its dialogs to `e2e/views.ts`. A dialog that is missing there fails a test, also one of React Aria in a popover.

### A form

`src/documents/document-form.tsx` is the example. Its rules are in two files without markup, so that another form can follow them: `draft.ts` knows what the user has changed, and `use-document-form.ts` saves it.

- **A save sends only the changed fields.** The page asks for the object again before the save. A list such as the tags is put together from both changes. The page takes over the state that it has read with `flushSync`, before the request goes out. The answer can be faster than a later render, and the changes of somebody else would then look like entries of the user.
- **A save never lands on a state that nobody has seen.** The change goes with `unchanged_since`, the time of the state that the page has read. If somebody else was faster, the server answers 409, and the page begins again with the newer state. [The additions of Depaper](../docs/api-resources.md#additions-of-depaper) describe the parameter.
- **What the user cannot see stays.** A tag, a linked document, a user or a group without a name for this user is one entry, for example "2 private tags". It goes away only after a question. A removal of tags goes as `remove_tags`, so that the server also keeps a private tag that came in the meantime.
- **Nothing replaces the value of somebody else without a decision.** If somebody else has saved the same field, the field shows the other value with two buttons, one for each value. Until the user has pressed one, no save is sent. The page then shows the section of the field and gives it the focus, because the user may look at another section. A decision counts only for the value that was on the screen.
- **The page says what the server made of a save.** `tag-changes.ts` compares the tags of the answer with the ones that the page showed, and `SavedTags` names each difference with the reason. Before a save, it also finds tags that somebody else has added below a tag that the user has removed. They would go away with it, so the user decides. No live message says that somebody has moved a tag, so a save that removes one loads the present tree first (`newest-tags.ts`), and sends nothing without it. The menus for many documents do the same. If the settings take inbox tags away with each save, the page names the tags below them before the save (`goneWithInbox`).
- **A request without an answer is neither saved nor lost.** The form then reads the object once more. `hasArrived()` in `draft.ts` compares it with what was sent: if everything is there, this was a save. If not, `save-unanswered` says that nobody knows yet. When a newer state shows the changes later, they are the own ones, and no conflict with somebody else.
- **An entry in a custom field that somebody has deleted stays on the page**, to be read and copied. The form leaves it out of the request, so the rest can be saved.
- **Entries go away only after a save that had them, or after a clear yes of the user.** `forget()` of a form and everything like it comes after one of these two. So the dialog for the access asks before the document goes to somebody else, and the question before a deletion names the entries. When the access or the document goes away in another way, the page stays with the entries.
- **An answer with the object does not mean that the user still sees it.** Whoever gives the own document away gets it for the last time in this answer. `isStillSeen()` from `src/api/queries.ts` reads `user_access.view`, and the page closes if it is false.
- **What is typed is an entry, also when it is no value yet.** A name that is not in the list and a date without a year stay in their field. They stop a save with a message, lead to the field, and count as unsaved. `DateField` gives an empty text while its date is not complete. `ChoiceField` and `TagsField` give the open text to the form through `onTyped`. A control of a library can throw such a text away or make a value of it: check what it does with half of an entry.
- **An entry stays until the server has it.** A newer state of the object changes only the fields that the user has not touched. What is typed while a save is running stays too.
- **`useUnsaved(changed, path)`** from `src/parts/unsaved.tsx` asks before entries get lost: after a link, the back button, a reload, a closed tab, and another object in the same page. `path` is the address of the form. Nobody is asked while the address stays the same or goes below it. It returns a function that the form calls before it leaves by itself, for example after a save. The entries of other forms stay protected.
- **An answer can come late.** The user can then already type on another page. So everything that opens another page after an answer first asks the function of `useIsHere()` from `src/parts/here.ts`. While another page loads, `useIsLeaving()` makes the fields of the old one inert. The address changes a moment before React draws that, so a form with entries asks `useIsHere()` too before it takes one.
- **`ActionButton` and `IconButton` keep the focus while they are disabled**, and they do nothing then. So a save with the keyboard does not send the user to the top of the page. Do not use the plain `Button` of React Aria for something that can be disabled. The Enter key in a field sends a form also without its button, so `onSubmit` must check again whether it may save.
- **Give a text field the focus by yourself only when `hasMouse()` from `src/parts/media.ts` is true.** On a phone, the focus opens a keyboard that covers half of the page. A dialog that only asks for a text is the exception.
- **The keyboard on the screen of a phone never covers the field with the focus or the button to save.** Chrome and Firefox make the window smaller for it, because `src/frame/visible-area.ts` asks for that. Safari only covers the page. There, the same file sets `--visible-top`, `--visible-height` and `--visible-end`. Whatever has its place at the edge of the window needs them.
- **`AtEnd` from `src/parts/at-end.tsx` has the buttons that save a page.** They stand in a row of the frame below the page, and not over it. So nothing is behind them, whatever a failed save says there. Do not use `position: sticky` or `scroll-margin` for this: Safari does not use the margin when a field gets the focus.
- **A dialog with entries has `isForm`.** A click beside it then does nothing, so nobody loses the entries. Escape and "Cancel" still close it. A question and a dialog that saves at once close with the click.
- **`Dialog` gives the focus back.** Leave this to it: if something else has the focus before React Aria has given it back to a table, the table takes the first button of the cell. And `useFocusStays()` from `src/parts/focus.ts` does the same for a list whose entries can be removed. `LaterPart` gives it from "Try again" to the part.

### Suggestions

`src/documents/suggestions.tsx` shows what the server [suggests](../docs/documents.md#suggestions) for the fields of a document. The page asks by itself for a document from the inbox, and otherwise after a click.

- **Nothing moves.** An answer can come while the user types or is about to click. So the offers lie in the line of the label, on the free place beside it, and never below the field. A form without suggestions looks the same as before, and the next offer is at the same place in each document.
- **An offer is only an entry of the form.** One click takes it, and nothing is saved. "Discard changes" brings the old value and the offer back. `offersOf()` compares the answer with the entries, so what the form has already is no offer.
- **The value that made room for an offer becomes an offer itself,** as the first one and with an arrow back. So one click undoes the other one, and all further entries stay. A tag takes nothing away, so it needs no such way back.
- **A name is whole or in the menu, except for the first one.** What does not fit into the line is behind the button "3 more", which opens a menu with all of them. If already the first name is longer than the line, it ends with an ellipsis, because its beginning says more than a number. Its hint, its name for a screen reader and the menu have the whole one. `useFitting()` measures the line for that.
- **The offers do not change below the pointer.** The page asks again only after a click, or when the document has another text. The next visit of the document asks again too.
- **A typed name never takes an offer.** An offer can appear between two fields while the user goes from one to the next with Tab. `data-between-fields` keeps the letters from the keys of the page, and a space right after a letter presses nothing.
- After an offer is taken with the keyboard, the next one gets the focus, or the field after the last one. After a click, the focus stays at the field without opening a keyboard on a phone. After a choice from the menu, the button of the menu has the focus, or the next offer if this button is gone (`findLostFocus()`).
- The language model (#210) will need more: a choice of the source, a title, and names that do not exist yet.

### Fields for all kinds of values

Each input is a part of its own in `src/parts/`. It takes `label`, `value`, `onChange` and `error`, and knows nothing about the page around it.

| Part                       | Value                                                                                             |
| -------------------------- | ------------------------------------------------------------------------------------------------- |
| `DateField`                | a day as `2026-03-09`. The calendar loads when it opens. `isOptional` allows no day.              |
| `NumberField`              | a number in the way of writing of the user                                                        |
| `MoneyField`               | an amount as `EUR99.90`                                                                           |
| `LinkField`                | an address. It is a link only with `http`, `https`, `mailto` or `tel`                             |
| `ColorField`               | a color as `#7722aa`, to type, to pick or by chance. An empty text is no color.                   |
| `SecretField`              | a new password. The browser does not fill it in, and a button shows what the user has typed       |
| `YesNoField`               | yes, no, or no answer                                                                             |
| `ChoiceField`, `TagsField` | one entry of a list, and tags with the ones above them                                            |
| `ManyField`                | any number of entries. `TagsField`, the linked documents and the users and groups are built on it |
| `CustomValueField`         | the value of a custom field, with the input for its type                                          |
| `SharingFields`            | the owner, and who may see and change an object. `SharingDialog` has them for one object or many  |
| `MatchingFields`           | the rule by which the server assigns a tag, a correspondent, a type or a path, with its pattern   |

- **A field never cuts what the user has typed, and never hides what is stored.** A currency with four letters stays in the field and stops the save. An amount of an old installation in an unknown form stands there as it is, with a note, and goes back unchanged.
- **A guess is never saved.** A text that is no date, number or amount comes back as `Unclear`, with the typed text. The field shows the reason when the user leaves it. A form must stop the save while `isUnclear()` is true for one of its values.
- `src/text/typed-date.ts`, `typed-number.ts` and `money.ts` read what a user has typed. Their tests have the table of cases. `1.234` is a different number in English and in German, so they follow the language of the user and accept only what is clear.
- The rights for one object come from the server, in `user_access`. Do not work them out from the owner and the groups. `SharingFields` warns before a user gives an object away, and says only that the access can end.

### Requests

`src/api/client.ts` is the only way to the API. It is typed from the files in `api/`, and it sends the CSRF token. `body()` returns the answer or throws a `RequestError`, whose `kind` says what went wrong:

| `kind`       | What happens without any code on the page                                                                                                                                                  |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `signed-out` | A dialog opens the sign-in in another window. The page stays as it is, with everything that the user has typed.                                                                            |
| `away`       | If `healthz` does not answer either, a message stands above the page until the server is back. Then everything loads again once. Otherwise only what has failed is asked again, see below. |
| `busy`       | A question is asked again after the time in `Retry-After`, see below. The user can send a change again: with a 429, or a 503 with this header, the server has changed nothing.             |
| `forbidden`  | The interface reads the rights again, so that a control that is not allowed goes away.                                                                                                     |

**Silence is a failure too.** Each question gives up after a minute if no answer has begun, so nobody waits for ever, and the clock below hears of it. A question that is quick for the server, or that somebody waits for, has the shorter limit `answerLimit()`. A change has no limit, because nobody could say whether it still arrives.

One address can fail while the others work, for example behind a proxy that limits the requests, or when the database has too much to do. `src/api/server-state.ts` has one clock for all questions that can succeed later: the ones without an answer, with a 429 and with any 5xx. Its pauses are 1, 2, 4, 8, 15 and then 25 seconds. If a failure has named a longer time in `Retry-After`, the next pause is as long, up to a minute. A pause gets its length when it begins, and nothing that fails meanwhile moves its end. **Do not repeat a request with a timer of your own, and do not take the answer of another address for a sign.** `subscribeToBack()` tells when to ask again, and a query needs nothing.

When a query of the open page has failed with all its repeats, a message above the page says that a part does not load. It goes away with the answer, or when the open page does not need this query any more (`src/start/failing.ts`). A question without a query that repeats itself, like the one for the imports, says the same with `setFailing()`.

The clock never repeats a change. After a change that is `away`, nobody knows what the server has done. Say so, and do not offer to send it again without a look at the result. A 502 or 504 is always of this kind, also with `Retry-After`: the gateway has given up, and the server can still be at work. At the end of the pause, the page loads everything once, so it shows by itself what has arrived.

A page itself shows only that its own request failed: with `Failure` in the place of missing data, with the texts of `reasons` at the fields of a form, or with `notify()` for something without a place. It keeps what the user has typed.

`may(myself, 'change_document')` says whether the user has a right. Do not show a control that the server would refuse. The server checks each request in any case.

### A long list

`src/documents/list-page.tsx` is the example. These points are decided:

- **The address has the state.** Order, page and filters are in the address, so a bookmark, a shared link and the back button work without more code. `sort`, `reverse`, `page` and `view` belong to the interface. Every filter that the API description names goes to the API with its name (`filtersFrom()` in `src/documents/list-address.ts`), also when no menu shows it. The filter bar then has an entry for it that can be removed, with words from `src/documents/filters/words.ts`. A test fails when a parameter has no words. The page names every other parameter in a message, because the server ignores it without a word, and so does a filter with a value that the server cannot read. A new parameter of the interface must be in the list `own` there.
- **A filter is never shown when the server does not apply it.** `src/documents/filters/choices.ts` reads what a menu shows from the address, and writes it back. No component keeps a filter in its own state. The exception is a text that the user is typing, until it is long enough. On a phone, `filter-bar.tsx` shows only the menus in use, and one button for the others.
- **A period such as "this month" stands in `query`,** beside the words of a search, as in the views of v3.6.3. `src/documents/filters/query.ts` takes it apart: the menu for the dates has the periods, and the text field has the rest. Everything else about a date stays in the text field. A period that nobody changes keeps its text, sign for sign. The periods stand in front of the words, because an open quote would take one behind it out of the menu.
- **All days are the days of the server.** `useServerDay()` takes the time zone from the settings of the server and changes at midnight there. `days.ts` counts like `crates/search`, and `proxies/dates.spec.ts` compares both. The menu says so when the date is another one in the browser.
- **At midnight, a list with a period loads again,** because "today" has other documents then. While something is selected or a dialog for it is open, the list stays, and a message has a button to load it. An action for the whole list is refused until then, because the server would take the documents of the new day.
- **"Shared with me" is `owner__id__none`,** as in the views of v3.6.3: every document that the user can see and does not own. For an administrator, these are all documents of the others, also those that nobody has shared. The documents without an owner are in it too, so the menu has a switch for them.
- **With only a period, the newest document is the first one.** The server sorts by relevance as soon as there is a `query`, and all documents fit a period equally well. So `orderingOf()` asks for the date. A chosen order always wins.
- **A control changes only its own parameters.** Use the functions `with…()` of `list-address.ts`, which copy the address and leave the rest alone. A new filter also deletes `page`. Each choice is a step for the back button. A word that the user types is one step, and not one for each letter.
- **Who needs everything uses `allPages()`** from `src/api/all-pages.ts`. The server gives at most 100,000 entries at once, and an archive can have more documents. It reads all pages, and begins again if the list changes between two of them. For documents, it asks for 25,000 numbers at once, because a slow server needs too long for more. So nothing is left out without a word.
- **The key of the query has the order, the page and the filters.** So an answer that arrives late never replaces a newer one, and TanStack Query cancels the request that nobody needs. `keepPreviousData` shows the old rows until the new ones are there.
- **The server cuts the list into pages** of 100 documents at most. The page has all rows of one page. A list that comes as a whole, for example the names in a menu, uses `Virtualizer`: a test shows that the menu stays fast with 5,000 tags.
- **A link in a row is a `RowLink`, a button is a `RowButton`.** The row has an action itself, and React Aria takes a press of half a second for a long one. A normal link then does nothing after a slow click.
- **Names come from maps.** A document has only the IDs of its tags, correspondent and type. `useNames()` loads all names once and keeps them for a minute. Look a name up in the map, and never search the whole list for each row. An ID that is not in the map is private or deleted, and the page says "Private". A map is `null` when the user has no right to see the names.
- **A change of somebody else appears by itself.** `useFreshList()` asks every 20 seconds how many documents the filtered list has and which one changed last, and loads the page again after a difference. With the live connection, the list loads soon after a message about a document. The questions find what no message told.
- **The way back leads to the same place.** `src/documents/place.ts` keeps the scroll position for each address, and the document that was open. The links to a document carry the query of the list in the state of the history, so "previous", "next" and "back to the list" also work after a reload.
- **A step leads to a document that exists.** The list on the page can be some seconds old. When the next document is gone, the page goes on to the one behind it. The buttons for a step belong to `DocumentPage` and not to the view of one document, because a click does not count when its button goes away in the middle of it.
- **"Next" follows documents, not places.** The list changes while the user goes through it. `walk.ts` remembers the order in which the documents stood, and `useNeighbors()` compares it with the list by the IDs. It asks for the IDs of a hundred documents on both sides in one request. Two pages of the list from different moments do not fit together, and a document between them would be left out.

What the list looks like (`src/documents/display.ts`) is no part of the address: the form, the visible fields and the last filters stay in the browser, for each user. A tab stores only what the user has changed in it, so that two tabs do not overwrite each other. A new field of a document needs an entry in `fields` there, and its place in `list/table.tsx` and `list/parts.tsx`. The custom fields that the user has switched on are in the same object, as `custom_field_<id>`. Their definitions load only then, and the titles of linked documents come with one request for the whole page of the list.

### A short list with actions

`src/trash/trash-page.tsx` is the example, for a list with pages of 25 rows where the user does something with one row or with several. `src/attributes/labels-page.tsx` adds a filter (`SearchFilter`), an order and a choice over all pages.

| Part                     | What it does                                                                                                                                                                                                        |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ChoiceTable`            | a table with a box in front of each row. `isFixed` is for a row that this user cannot change. The arrows go from the row to its buttons, and the table is one stop for Tab. With `order`, a press on a title sorts. |
| `useRowSelection(shown)` | the chosen rows. Only rows on the screen can be chosen, and a row that goes away is not chosen anymore. For a selection over all pages see [above](#a-selection).                                                   |
| `ListLine`               | the line below the list with the numbers and the pages                                                                                                                                                              |
| `RemovalQuestion`        | the question before something is removed. No button has the focus, so one Enter too much removes nothing. With `change`, the question is another one now: it says so, and takes the focus back from its button.     |

- **A question with a number is about exactly the objects that it has counted.** The page reads their IDs before the question opens, and sends these IDs. What comes to the list meanwhile stays, because nobody has agreed to it. If one of them is gone, the server refuses the request with it, and the page says so. A tag also takes the tags below it. So the page names these too, in `expected_ids`. If the server finds one more, it deletes nothing, and the page asks again with the new number.
- **A button that this user cannot use for one row has a `reason`.** `IconButton` then does nothing but say it, for the pointer, a finger and a screen reader. A function that the user has for no row is not there at all.
- **Many documents go in portions.** `src/trash/work.ts` sends 200 at once, one request after the other. The work goes on when the user opens another page. If something fails, the message says how many are gone for good, and only then what went wrong. Labels go in one request, because the server deletes thousands of them in a few seconds. So all of them go or none.

### Background tasks

`src/tasks/` has the page with the tasks. It asks again every five seconds, and a switch stops this.

- **It is a list and no table,** because an entry can be opened, and a phone has no room for columns. `Entry` draws only when its task has changed. The open entries and the selected ones are kept by their IDs, so nothing closes when new tasks come.
- **On a phone, the tasks come first.** The filters are behind a button that says how many are in use, and the orders for the selected tasks are in a menu. `orders` in `tasks-page.tsx` has them for the menu and for the buttons of a wider window.
- **Nothing on the page is read out by itself.** A number that changes every five seconds would interrupt a screen reader. So the list has no `role="status"`.
- **Only a task that has ended can be dismissed.** The failure of one that still runs would be hidden too.
- **"Dismiss all" is about the tasks that had ended when the question opened.** `readEnded()` in `requests.ts` reads the end of the newest one, and counts all until then. The request has the same filters and the same time. So the server can hide 50,000 tasks without a list of their IDs, and a failure that came meanwhile stays.
- **`task_id` in the address** comes from other programs. The page makes a filter of it. This search also finds dismissed tasks, and all others leave them out.
- The parts of a task that depend on its type have no fixed form in the API. `task.ts` reads them, and an unknown value counts as missing.
- A task does not say that its file was in the archive already, unless the server has refused it. So the page asks which of the new documents have an older copy (`olderCopiesQuery`).

### Users and groups

`src/accounts/` has their page. `useRecordForm()` is the form of both dialogs.

- **The server decides.** The page locks what the server would refuse, but only the server knows everything, for example that somebody has more rights than the person who changes the password. Its reason then stands in the dialog.
- **A save sends only what the user has changed.** It reads the account first, so a right that somebody else has just given stays. For a name that two people have changed, the dialog asks.
- **`rights.ts` has the rows of the table** in groups that a person looks for, and not in the order of the API. A heading is a row like "Everything": it has a name and one box for all rights below it. A right of the server without a row is never lost: a press on "Everything" does not touch it, and the dialog says how many there are.
- **Rights from groups follow the groups in the form**, and not the stored ones. Somebody who may not see the groups gets them from `inherited_permissions`.
- **The table is one stop for the Tab key**, and the arrow keys go from box to box. The name of each box has its row and its column. On a phone, there are no columns, and each box has its word beside it.
- **A new password ends all sessions of the account.** For the own account, the page leads to the sign-in. After a lost answer, nobody can read whether the server has the password, so the dialog sends it again.
- The code of an app after the password goes away at once, and not with "Save".

### Mail accounts and mail rules

`src/mail/` has the page. `account.ts` and `rule.ts` have what the forms know without a page, and what goes to the server.

- **No password comes from the server.** Its answers have asterisks. The form begins with an empty field, and its dots are only a placeholder. An empty field means that the stored password stays. This holds for every `SecretField` with `isStored`. The button that shows a password is there only for a typed one.
- **A new server, port or encryption needs the password again.** The API wants this too, so that nobody with the right to change an account can send its password to another server.
- **The test of the connection takes the values of the form** and stores nothing. The words for a failure come from the server. The page adds where a user finds the right values, and takes the result away when a value changes.
- **Nobody turns on a rule that empties its folder without reading it.** "Delete" says below the choice what goes and what stays. If a rule without a condition deletes or moves mails, a note stands beside "Save", and the switch in the list asks with the same words (`emptyingWords()`). If only the change of somebody else makes it such a rule, the save stops once (`needsLook`). The list shows the action of each rule.
- **`Deeds` and `useSwitch()` from `src/parts/` are for each list like these:** the buttons of an entry, which are a menu on a phone, and a box that turns an entry on and off at once. The last press counts, also while the server still works on the one before. The box shows the answer of the server until the list is newer, and says when no answer came.
- **A field that has no effect is not there**, for example the names of files when the rule takes only the mail itself. Its value goes to the server as it was.
- "Fetch mails now" gets its answer before the mails come. The result is on the page for tasks.
- **The processed mails ask inside of their dialog** before records go away, in the bar with the buttons. "Delete" then stands where the button was that has opened the question, so `ignoreSecondClick()` drops the second click of a double click.
- The buttons for Gmail and Outlook come with [#205](https://github.com/stokaro/depaper/issues/205).

### Log files

`src/logs/` has the page with the lines of the [log files](../docs/logs.md).

- **Only the end of the file comes again and again.** The page asks for 200 lines every five seconds, and `joined()` puts them behind the ones that it has. If the two do not touch, it looks 5,000 lines back. If nothing fits there either, for example because the file is a new one, one number is left out, and whoever reads sees that lines can be missing there.
- **Each line has a number**, which it keeps while the oldest ones go. So a line stays the same element, and a selection in it stays too.
- **Whoever scrolls up reads something.** The page then holds these lines, and nothing moves, also when the file turns over. At their end, the new ones come behind them, and the user goes on reading. Only at the newest line, the view follows again.
- **All lines are in the page**, also the ones out of sight, so that the search of the browser finds them.
- The area has no role that reads new lines out. A screen reader would never be silent.

### User profile

`src/profile/` has the dialog behind "Your account" in the user menu. [User profile](../docs/profile.md) describes the API.

- **The profile shares the account form.** It uses `useRecordForm()` and `AccountDialogFrame`. Changes to tokens, connected accounts and the second step take effect immediately. Those controls sit outside the form in `others`.
- **The initial request omits the token.** The dialog selects fields with `?fields=` and leaves out `auth_token`. "Show" and "Copy" request the token alone. The client keeps it out of query keys, notices, URLs and browser storage. Mutations with a secret in the response use `gcTime: 0`.
- **`copyLater()` gives the clipboard a promise,** because Safari lets a page copy only while it handles the press.
- **The recovery codes come once.** If the answer gets lost, the dialog looks whether the second step is on, and says how to get new codes.
- A new password ends the session. The dialog says it for two seconds, and then the page for the sign-in opens.

### Workflows

`src/workflows/` has the page and the editor. `workflow.ts` knows without a page which fields belong to each type, what goes to the server, and what is missing.

- **The server says which types run,** with `workflow_parts` in the answer of `/api/ui_settings/`. `parts.ts` reads it. The list and the editor have a sign for everything else, because a workflow from an old installation can have an action that nobody carries out. There is no second list here.
- **A request has only what is new.** An entry that nobody has touched goes along with its ID and its type. So a filter with the ID of an object that this user may not see stays, and so does an entry of somebody else. The switch in the list sends only `enabled`.
- **A copy has no IDs.** Otherwise the original would lose its triggers and actions.
- **The triggers and the actions each stand in an object,** `{ entries: [...] }`. `draft.ts` merges plain lists, but the order of the actions counts, and nobody can merge two versions of an action. If two people change them, the dialog asks.
- **A refusal has positions.** `reasonsAt()` takes the reasons for one entry out of the answer. The entry opens, and the words go away when its value changes.
- **Tags for a filter use `PlainTags` and not `TagsField`.** A tag of a document comes with the ones above it. In a filter, they would mean other documents.
- `TurnedOff` stands in the question before a label, a mail rule or a custom field goes away. The server turns off the workflows that filter by it.
- The builder for queries about custom fields comes with [#218](https://github.com/stokaro/depaper/issues/218), here and for the list of documents. Until then, the condition is a text.

### OCR templates

`src/forms/` has the list and the [template editor](../docs/ocr-templates.md). Choose a sample by title, draw a rectangle on its page and pick the field for the result. A test reads the version on the screen. It changes no document. The sample can be replaced without losing the zones.

- Use **Add zone** and the arrow keys to position a zone without a mouse. Shift moves it ten pixels. The number fields also set the size. Escape cancels a drag. **Pan page** lets a finger scroll an enlarged page.
- Each zone keeps the size of its source page. Zoom affects only the display. Tests pass the original coordinates and source size to the server.
- A rename leaves the zone IDs in place. A change to a zone sends the whole list with its previous values in `expected`. The server compares the list and the page dimensions under the lock before replacing it. On a conflict, keep the editor open so the user can copy the entries.

### Tags, correspondents and document types

`src/attributes/` has their lists and their dialog. `kinds.ts` is the only file with the requests, so a new kind needs its entry there and in the tables of texts. A storage path has a template too, and `template-fields.tsx` asks the server for the name that it gives to a document. Only the server knows the language of the templates, so the interface checks nothing itself. `LabelDialog` creates or changes one label from any page, and knows nothing about it. It stays open if the user types something while it saves. After a new label, the next save then changes this label. So `onSaved` can run more than once. Load it with `LaterDialog`, as the fields of a document do.

- **The server has no `unchanged_since` for labels.** The dialog reads the label again before it saves, sends only what the user has changed, and asks when somebody else has changed the same field. Between these two requests, a change of somebody else to the same field can still get lost.
- **"Cancel" works while the server is busy.** The dialog goes, the field behind it stays as it is, and a notice says how the save has ended.
- **After a change, call `loadLabelsAgain()`.** It loads the lists, the names in the fields and the documents again.

### Custom fields

`src/custom-fields/` has the page with all fields, and the dialog that creates and changes one. The page of a document and the menu for many documents open the same dialog for a new field.

- **The list of choices is dangerous.** The server stores it as a whole, and the documents lose the value of each choice that is missing. So `definition.ts` makes each choice a field of its own in the draft, as `documents/draft.ts` knows it. A save reads the field right before, and changes only the choices that the user has changed. A choice that somebody else has added stays, and one that somebody else has removed does not come back with its old ID.
- **`removed_options` closes the last gap.** It names the choices that go away on purpose. If somebody adds another one between the reading and the writing, the server answers with the status 409, and the page reads the field again and repeats the change.
- **A choice is marked when it is empty or double,** but only if the user has touched it. The server allows double names, and an old one must not stop another change. A new choice without a text is left out.
- **After a save without an answer,** nobody knows what the server has. The next save reads the field, and `refreshEntries()` takes out what has arrived. A new choice gets the ID from the server there, so it is not added twice. What the user has entered since then goes to the server.
- After a change, `loadFieldsAgain()` loads the names, the documents and the saved views again.

### The sections of a document

`documents/:id/:section` shows one section beside the preview. `src/pages/documents.ts` has the names, and `hasSection` in `document-page.tsx` says which ones this user has. The address of any other section leads to the details. Each section loads its script and its data when it opens, and shows its own error, so the rest of the page goes on working.

- **The text of a new note belongs to the page and not to its section.** `useNotes()` in `use-notes.ts` keeps it while the user looks at another section, and `useUnsaved` asks before it is lost. If the answer to a new note does not come, nobody knows whether the server has it. The page then says so, loads the notes again, and empties the field only when the note is there.
- **`Markdown`** from `src/parts/markdown.tsx` shows a text that somebody else has written. It turns the text into React elements, so nothing in it can become markup of the page. HTML stays a text, a picture becomes a link, and a link shows where it goes. It knows headings, lists, quotes, code, bold, italic and struck text, and no tables. `markdown-blocks.ts` and `markdown-inline.ts` read a text in one pass, with a limit for nested parts, so a bad text cannot stop the page. Keep these limits when you add something.
- **`foreignLink()`** from `src/parts/safe-link.ts` decides whether an address from a file, a note or a history can be a link. Use it for each address that no user of this page has typed.
- **`history-lines.ts`** turns the changes of an entry into lines with names. A name that is missing is private or deleted, and the page cannot tell which. A new field of a document needs its name in the table there. A field without one shows the name that the server sends.
- **`CopyButton`** from `src/parts/copy-button.tsx` puts a value into the clipboard and says so.

### Share links

`src/shares/` has the dialog with the links to a document and the one for a link to many. [Share links](../docs/share-links.md) describes what the server does.

- **`shareAddress()`** makes the public address. Never write an address of a link into a message of the console or into an address of the interface.
- **A new link goes into the clipboard, and its button says so before.** Safari allows this only at the moment of the press, and the address comes later from the server. So `copyLater()` gives the browser a promise. If the browser refuses, the dialog has the address in a field, and its text is selected.
- **The dialog with a ZIP file asks every two seconds** until the file is ready. The link has its address from the start, so the user can close the dialog before.
- **The reason why a link does not work** is only for its creator and for those who may delete it.
- **`links-page.tsx`** has all links, with one tab for each kind. It asks the server every five seconds, because the state of a ZIP file changes and somebody else can delete a link. An ended link has no button to copy it.

### The preview of a file

`src/viewer/` shows files. Other pages use three parts of it. Each one takes a document of the API, with its `versions`, and shows the newest file of it. `mime_type` and `archived_file_name` of a document belong to its first file, so nothing but `fileOf()` in `file.ts` reads them. The addresses name the version, and `file-parts.ts` compares the header `Depaper-File-Mark` of all parts, so a page never gets a mix of two files. The `ETag` is no use for that, because a new title changes it:

- **`FilePreview`** is the large preview. It fills its place. On a phone, its controls have one line, and the field for the search comes with a tap. `words` are marked in the file from the start. A new version opens at the page of the old one.
- **`PreviewControl`** is a sign for a row or a card. A click opens the file in a new tab. After half a second of rest, a small window shows the file. A row can have it without a cost, because nothing is loaded before that.
- **`PrintButton`** opens the print dialog with the same file that the preview shows. It renders nothing for a file without a preview.

`displayOf()` in `file.ts` chooses how a file is shown:

| File                                         | Shown as                                        |
| -------------------------------------------- | ----------------------------------------------- |
| PDF, and every document with an archive file | pages, with PDF.js or the viewer of the browser |
| `text/plain` and CSV                         | text, at most the first megabyte                |
| TIFF without an archive file                 | pages, see `tiff.ts`                            |
| other pictures                               | picture, if the browser knows the format        |
| everything else, also HTML and mail          | a message with a link to download the file      |

A file is hostile until the opposite is shown. Never put its content into the page as HTML, never open it in a frame except a PDF, and never give PDF.js a scripting manager or form fields. `dev/files.ts` has a document for each kind of file, also with scripts, damaged, slow and with a connection that breaks. They are not in the list: open `/documents/900001` and the numbers after it, or the list of files at `/parts`.

Viewing and printing a protected file keep the password in `passwords.ts`, in the memory of the page. It is gone when the last part using the file leaves the page. Only confirming password removal sends it to Depaper, in the body of the POST. Keep it out of query and mutation caches, addresses, notices and task records.

The page editor loads the selected original through the same range reader as the viewer. It draws only visible pages. The plan stays in memory until the user confirms. The server runs qpdf and hands the results to the import queue. See [PDF operations](../docs/documents.md#changes-of-the-pages).

[The decision record](../docs/decisions/web-stack.md#the-preview-of-a-file) has the reasons for printing, TIFF and loading in parts.

### Preferences

`src/preferences/table.ts` has the names, types and defaults of all preferences of a user. `usePreference()` reads one, and `useApp().preferences.change()` saves it. A change is visible at once. The store reads the newest object before it writes, so another tab and another program do not lose their changes. The names are the ones of the reference. A preference that only Depaper has begins with `depaper.`, so that it never means something else to another program.

`src/settings/` is the page where a user changes them. It has four parts, and `src/pages/settings.ts` has their addresses.

- **One form has all parts.** An entry stays while the user looks at another part, and one save stores all of them. A tab still asks before it opens another part, so that nobody forgets the save. It asks once about the same entries, and not during a save.
- **The entries are in the store, not in the page.** They live from `openEntries()` until the page closes. `tryOut()` adds one, `takeBack()` takes one or all of them back, and `saveTried()` stores them in one request. The interface shows the ones in `visibleAtOnce` of the table before they are saved, for example the color. Everything else counts after the save.
- **A save ends when it is known what the server has.** If no answer comes, `saveTried()` waits for the server and reads the object again. Until then, nobody can say which value is the saved one, so also the former value of a field is an entry.
- **A change that the server has refused at another place is an entry too.** Otherwise the page would show it as saved, and nobody could save it. A page with its own "Save" and "Discard changes" calls `change()` with `isEntry`: it has the entry itself, so the store forgets a refused change at once.
- **The last thing that the user does counts.** The button that makes the navigation narrow and the dialog that arranges it (`src/frame/arrange-dialog.tsx`) save at once. They take the entry for the same preference out of the form, and leave all others.
- **A save sends only what the user has changed.** So an open decision stays open, for example about the check for new versions. If two tabs have the same preference, the last save wins.
- **In a list, only the entries of the user change.** The server stores a list as a whole, and a page can be open for days. So `forNewest()` in `table.ts` compares the list with the one that the user saw, and changes only these entries in the newest one. What another device has put in stays, and what it has taken out does not come back. This holds for every change that goes through the store. A list also keeps names that Depaper does not know.
- **A new field** needs its entry in the table, its texts, and a `Switch`, a `Pick` or an input of `src/parts/` in one of the four files. If its function does not exist yet, its `Group` gets `planned` with the number of the task, or `Planned` stands in front of the field. The choice is stored, and the page says that it has no effect yet. Remove `planned` together with the task.

**A page that creates an object with an owner sends `newestObjectAccess()` from `src/preferences/new-objects.ts` with it.** It has the owner and the access that the user has chosen on the settings page, or the user as the owner, and asks the server first, because the choice can come from another device. This is also true for an object that comes from a field, such as a new tag on the page of a document. The dialog says when the object gets no owner or another one, as `src/attributes/label-dialog.tsx` does. Only documents do not get them, as the page tells the user.

### Notifications

`notify()` shows a short message that goes away. An alarm also stays in the list behind the bell. Use it only for something that has no place on the page.

### The live connection

`useApp().live.listen()` gives a part of the interface all messages of the [live connection](../docs/live-connection.md), and tells when the connection begins and ends. There is one connection for the page.

- `src/api/live.ts` keeps it and opens it again with growing pauses. It counts as open after its first message, and as dead after 75 seconds without one. A page never needs it, and its end does not mean that the server is away.
- `src/start/refresh.ts` loads the lists and the open document again after a message about a change. A list loads again 5 seconds after its last answer at the earliest, because another user can import a thousand files. A request that is already running comes to its end, or a slow server would never show a list during an import. After the end of an own change of many documents, it loads at once. The blocks of the dashboard have a longer pause.

### Uploads

`src/uploads/` sends new documents. `useApp().uploads.add(files)` is all that another page needs. The store keeps the files and their steps, so an upload goes on while the user opens other pages. It ends with the tab, and the browser warns before that.

- `store.ts` has the rules without the browser and without React: three files at a time, one more attempt after a lost connection, and the way from the task of the server to the result.
- `start.ts` connects it to the server. The [live connection](../docs/live-connection.md) brings the steps of an import, also for files from other programs of the user. A message has neither the name of the new document nor the reason of the server in words, so one question about the tasks follows the last message. Without the connection, `start.ts` asks every second while an import is open, and every 20 seconds otherwise.
- After each new live connection, `start.ts` asks once for what no message told.
- When the connection breaks during a transfer, nobody in the browser knows whether the server has the file. So each file has a random key, and the store sends the file again with the same key. The server adds it once and answers with the task that is there ([docs/imports.md](../docs/imports.md#send-a-file-again)). A file that the user chooses again gets a new key. Do not compare names: the server changes some of them.
- Each file goes with its size, and the server refuses another number of bytes. The store then sends the file again. The form has its own copy of the file, and `server.ts` keeps the form until the end of the request. In a test with `page.route`, WebKit sent 0 bytes without that.
- Until this answer comes, a new task can belong to the own file or to another program. The store shows it only after that. If it was too early, the answer brings both entries together.
- After a restart of the server in the middle of an import, the task ends with `next_task_id`, and the entry follows the next task.
- A question can fail at any moment, so each new task gets its entry before the next question.
- A question that comes again and again has the short time limit `answerLimit()`. With a longer one, a request that never gets an answer would hold the list up for a minute.

## How the server delivers the interface

`pnpm build` writes the interface to `dist/`. All addresses in it are relative, so that one build works under each path prefix. The server reads the folder `web` next to the program, or the folder in `DEPAPER_WEB_DIR`. The code is in `crates/http/src/web.rs`:

- Each address that is no file and does not belong to the API gets `index.html`, if the user has a session. Otherwise it leads to the sign-in page. That page is no part of `dist/`: the server writes it in plain HTML, so it works without scripts. Its only script adds the button that shows a typed password.
- A missing file below `assets/` gets the status 404.
- `<base href="/">` becomes the path prefix, for example `<base href="/paperless/">`.
- `<meta property="csp-nonce" content="">` gets a new random nonce for each answer, and the content security policy gets the same one. React Aria needs it for one style element. The policy allows only frames with a file of the server itself. The viewer of the browser stands in one, if the user prefers it.
- `<html lang="en">` and `<meta name="color-scheme" content="light dark" />` get the mode that the user has chosen, for example `data-theme="dark"`. So a dark interface does not begin with a white page. The two `theme-color` elements get another `media`, so that the bar of a phone has the same mode. The server changes nothing if the user follows the system.
- `manifest.webmanifest` is for a phone or a computer that puts the interface on its home screen. The server writes it, because it has the title and the path prefix of the installation. It needs no session, so it says no more than the sign-in page. `pnpm icons` draws its pictures from `public/icon.svg`.
- `<meta name="cookie-prefix" content="">` gets the value of `PAPERLESS_COOKIE_PREFIX`. `src/api/client.ts` needs it to find the CSRF token.
- `assets/texts/<version>/<language>/<part>.json` has the texts of a part. The version is the same for all of them, and it changes with each change of a text.
- Browsers keep the files below `assets/` for a year, because their names change with their content. They never store `index.html`.
- `vite.config.ts` puts a copy in the format gzip next to each file that gets at least 1 KB smaller, for example `assets/index-a1.js.gz`. The server sends it to browsers that accept gzip. It compresses nothing itself: pages and answers of the API hold secrets, and their compressed size would tell something about them.
- The folder has only files and folders. The server does not start with a link in it.

A change of one of these places in `index.html` needs the same change in `web.rs`. `dev/server.ts` does the same for the tests, except for the session and the caching.

If a script does not load, nothing of the interface can say so. So `index.html` has the words itself, and `base.css` shows them after ten seconds.

At the start, `src/start/load.ts` asks the server who the user is, before anything is visible. Without a session the browser goes to the sign-in page and comes back afterwards.

### Tests in the browser

`e2e/` runs against `dev/server.ts`, and all tests share this server and its documents.

- **All tests share one server, also its names.** A tag or a custom field that a test creates gets a name that comes last, for example `Zz` and a random number. `ownTag()` does this for tags. Otherwise another test finds it at the first place of a list.
- **A test that changes a tag, a correspondent or a document type begins with `ownArchive(page)`.** Every page shows these names, so the test gets a small archive of its own.
- **Give a field the focus before `fill()` right after a dialog has opened**: `await field.focus()`. In WebKit, `fill()` alone sets the focus and types before React has drawn the change of the focus, and that drawing takes the text away again. A person cannot be that fast.
- **A test that changes a document takes its own number**, `ownDocument(number)` from `e2e/test.ts`. No other test may use the same number. The comment there says which ones are free. Numbers from 200 to 279 are plain documents without tags or an owner, so a test writes into them what it needs.
- **A test waits for what a person sees**, for example the message "Saved.", and then asks the server. It does not wait for a time or for a request.
- `asUser(page, { permissions })` signs in a user with only these rights. The server of the tests then follows these rights for documents, and answers 403 and 404 as the real one does.
- **An answer that a test invents is one that the real server gives.** Look at the real answer first. A test about a rule of the server, for example who loses access with a change, belongs in `proxies/`, because an invented answer proves only itself.

### Tests with the real server

`../dev/proxies/test.sh` starts Depaper behind nginx, Traefik and Caddy and runs the tests of `proxies/`. `sign-in.spec.ts` is about the cookies and addresses behind each proxy. `interface.spec.ts` shows that the interface and the real server agree, in three browsers. `accounts.spec.ts` signs up in an empty archive and gets a new password, with [Mailpit](https://github.com/axllent/mailpit) as the mail server. [docs/reverse-proxy.md](../docs/reverse-proxy.md) has the configurations. `documents.spec.ts` is about the import, and `editing.spec.ts` finds, changes and shows the documents after it. `sharing.spec.ts` has two people with different rights: it is about custom fields, private entries and the shared access. `labels.spec.ts` creates, shares and deletes tags, also with two people. `bulk.spec.ts` changes many documents in one step. `users-page.spec.ts` gives rights to users and groups, and signs in after a change of the password.

`dist/licenses/` has the license texts of everything that is part of the build. It must stay in each package of Depaper. The data files of PDF.js have theirs beside them. PDF.js brings a version of Liberation Sans that is under the GPL. The build replaces it with the files in `fonts/liberation`, which come from [Liberation Fonts 2.1.5](https://github.com/liberationfonts/liberation-fonts/releases/tag/2.1.5) and are under the Open Font License. `pnpm build` stops when a file for the browser contains the words of a GNU license, so an update of PDF.js cannot bring another one unnoticed.

`DEPAPER_E2E_PORT=4322 pnpm e2e` uses another port, for example while another working copy runs its tests.

## Size

`pnpm build` fails when the interface becomes too large. A dialog loads with `LaterDialog`, a part of a page with `LaterPart`, and a page with `lazy` in the router. **Do not use `lazy` of React.** When its script does not load, everything up to the next error boundary goes away, with the entries of the user, and there is no second try. `pnpm check` refuses it. `LaterPart` shows a message in the place of the part, with a button to try again. The start has only the signs of `src/parts/start-icons.tsx` and the questions of `src/api/start-queries.ts`. New ones belong to `icons.tsx` and `queries.ts`, because a file as a whole belongs to the start or not. The limits and their reasons are at `sizeLimits` in `vite.config.ts`.

## Dependencies

`pnpm check` refuses a package whose license is not on the list in `scripts/check-licenses.ts`. Two settings need an explanation:

- `lightningcss` is removed in `pnpm-workspace.yaml`. Its license is MPL-2.0, and Vite works without it.
- `openapi-typescript` gets an own TypeScript 5 in `.pnpmfile.cjs`, because it does not work with TypeScript 7 yet.

## Screenshots

`pnpm screenshots` builds the interface and writes the pictures in `../screenshots/web-interface/`. Take new ones when a change is visible.

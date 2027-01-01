# Daily use

This page goes through a usual day: documents come in, you label them, and later you find them again. Each part links to the page with the details. If you do not have an archive yet, begin with the [first steps](first-steps.md).

The names of buttons and pages are those of the English interface. What you see depends on your [rights](administration.md#users-and-rights), so a page or a button can be missing. Functions that do not work yet are marked "planned".

## Add documents

| Way | What you do |
| --- | --- |
| Web interface | Choose **Upload** at the top, or drop files on any page. **Import status** shows the progress. You can close the page after a file has been sent. |
| Scanner or shared folder | Save the scan into the [consumption folder](imports.md#set-up-a-scanner). Depaper deletes the file there after the import. |
| Mail | Send it to a mailbox with a [mail rule](mail.md). |
| Another program | Use the [API](api.md#add-a-file-and-get-it-back). |

Depaper reads the text, looks for the date and gives the document the labels whose [rules](matching.md) fit. This takes a few seconds for a PDF with text, and longer for a scan with many pages.

If a file was not added, the reason stands beside its name in **Import status** and on the page **Tasks**. [Troubleshooting](troubleshooting.md#a-file-was-not-added) has the next step for each one.

## Keep an inbox

An inbox is a tag that each new document gets. Choose **New tag** under **Attributes**, give it a name such as "New", and turn on **Inbox tag**. The dashboard then counts the documents that wait for you.

1. Open the documents with this tag.
2. Check the title, the date, the correspondent and the type. Depaper offers [suggestions](documents.md#suggestions) from similar documents.
3. Remove the inbox tag and save.

With documents that are labeled right, Depaper [learns](automatic-matching.md) which labels new ones need. It learns only from documents without an inbox tag, so take the tag away only when the labels are right.

## Label documents

| Label | Use it for |
| --- | --- |
| Correspondent | The person or company on the other side. A document has one or none. |
| Document type | What it is, such as an invoice or a contract. A document has one or none. |
| Tags | Everything else. A document can have many, and a tag can be [below another one](documents.md#tags). |
| Custom fields | Values of your own, such as an amount, a date or a link to another document |
| Archive serial number | The number on the paper, if you keep the paper in a binder. Depaper suggests the [next one](documents.md#archive-serial-number). |
| Storage path | Where the [file lies on the disk](file-names.md#storage-paths). Most people do not need it. |

All of them are under **Attributes**, where you create, rename and delete them. A label can have a [rule](matching.md), for example for each document with the word "Invoice".

## Find a document

- **From any page:** type into **Search the archive** at the top. It finds documents, labels, saved views and more. The magnifying glass in the field shows the documents as a list. Enter does the same, but with a single suggestion it opens this one.
- **In the list:** choose filters above the list, for tags, dates, correspondents and [custom fields](documents.md#filters). They count together.
- **With a query:** choose **Full text** to use the [query language](search.md#query-language), for example `gas created:[2024 to 2025]`.
- **By likeness:** the magnifying glass on a card finds similar documents.

The list is a table or cards, and **Display** chooses the fields. To use the same filters again, save the list with **Views**. A [saved view](saved-views.md) can stand in the sidebar and on the dashboard.

## Work with one document

Open a document to see its fields beside the file. It has these parts:

- **Details** has the title, the date, the labels and the custom fields. Choose **Save** after a change. If somebody else has changed the document in the meantime, Depaper asks and does not replace anything silently.
- **Content** has the text that the search uses. You can correct it.
- **Notes** are for the people who can see the document.
- **History** shows who has changed what.
- **File data** has the names, the sizes and the checksums of the files.

**Download** gives you the original or the searchable PDF. **Upload a version** adds a newer file to the same document, and the [older ones stay](documents.md#versions). For a PDF, **Edit PDF pages** turns, removes, orders and splits [pages](documents.md#editing-a-pdf). The old file stays as an earlier version, or the old document stays beside the new ones.

You can keep five documents open at the same time. Each one is in the sidebar and keeps what you have typed.

## Change many documents

Select documents in the list, one by one, the page or the whole list. The bar above the list changes their tags, correspondent, type, storage path and custom fields. Depaper asks before it changes something, and says how many documents it is about.

![Two documents are selected, and the bar above the list has the menus for their labels and the menu Actions](../screenshots/guide/selection.png)

The menu **Actions** downloads them as a ZIP file, makes [one share link](share-links.md#bundles) for all of them, changes who may see them, turns or joins their pages, reads them again or moves them to the trash. It can also send them [by e-mail](documents.md#send-documents-by-mail) if the server has a mail server, and run a [workflow](workflows.md#run-a-workflow-by-hand) that has a trigger for that. The work goes on when you open another page, and a message says how it ended.

## Share

- **With another user:** choose **Owner and access** at the top of the document, and say who may see it or change it. [Who sees a document](administration.md#who-sees-a-document) has the rules.
- **With somebody without an account:** make a [share link](share-links.md), with an end if you can. The page **Share links** has all of them, and a deleted link stops at once.

## Delete

**Delete** moves a document to the [trash](trash.md). It can come back for 30 days, unless the administrator has chosen another time. After that, or with **Delete for good**, only a backup has it.

## Keys and appearance

Press `?` for the keys of the page that is open. `?` and single letters can be turned off for people who use speech input. **Settings** has the language, the form of dates, the colors, the messages and what the navigation shows. These settings are yours and come along to each browser.

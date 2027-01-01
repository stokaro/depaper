# File names

Depaper stores the original of a document as `documents/originals/0000012.pdf` in the media folder, with the number of the document. A template gives the files a name that people can read:

```sh
PAPERLESS_FILENAME_FORMAT='{{ created_year }}/{{ correspondent }}/{{ title }}'
```

The document then has the files `documents/originals/2024/Hollow Pine Energy/Invoice.pdf` and, if it has an archive file, `documents/archive/2024/Hollow Pine Energy/Invoice.pdf`. Thumbnails always have the number as their name.

The templates are those of paperless-ngx v3.6.3, and Depaper gives the same names, except for [a few cases](#differences-from-paperless-ngx). [Its documentation](https://docs.paperless-ngx.com/advanced_usage/#file-name-handling) has many examples.

The files follow their document: [a change of the title](#when-files-get-new-names) gives them a new name. Documents that need another place than the rest get [a storage path](#storage-paths).

## Which template counts

1. The template of the storage path of the document.
2. `PAPERLESS_FILENAME_FORMAT`, if the document has no storage path.
3. The default name, if there is no template.

A new version of a document uses the values of the document, and `_v2`, `_v3` and so on at the end of the name: `Invoice_v2.pdf`. Without a template, the name is `0000012_v2.pdf`.

The default name also comes in the place of a template that gives no name: because it has a mistake, uses an unknown variable, needs too much time, gives an empty text, leads out of the folder, or gives a name that is too long. The document is stored in any case, and the log says why its name is another one.

## Storage paths

A storage path is a template with a name, for example `{{ created_year }}/{{ correspondent }}/{{ title }}` with the name `Bills`. A document can have one, and then its files follow this template and not `PAPERLESS_FILENAME_FORMAT`.

`POST /api/storage_paths/` creates one, with the fields `name` and `path`. The template is tried before it is saved, with an invented document that has a value for everything. The answer is 400 at the field `path` if the template is empty, has a mistake, uses an unknown variable, or leads out of the folder. A template can still give no name to some documents, for example `{% if correspondent == 'Bank' %}bank/{{ title }}{% endif %}`. They keep their default names. The server does not know which custom fields the documents will have. So a template with `custom_fields` is refused only if it is not a template at all, or if it leads out of the folder, with or without a text in the fields. A wrong name of a field is accepted, so look at the result with [a real document](#try-a-template) first. The older style `{title}` becomes `{{ title }}`. A slash at the beginning is allowed, and the files are still in the folder of the documents.

After a takeover, a storage path can have a template that Depaper refuses. It stays, also if somebody changes the name of the storage path or its rule, and its documents have their default names.

## When files get new names

Depaper looks at the names of the files of a document after

- a change of the document, for example of its title, date, tags or custom fields, by a person, by many at once or by a rule
- a new version, or one that goes away
- its return from the trash
- a new label of a choice of a custom field, if the template has `custom_fields`
- another template or another name of its storage path
- the deletion of its storage path, or of a tag, a correspondent or a document type that it has

The original and the archive file of all versions get their new names together. If one of them cannot, none does. The document gets a new modification time when its names have changed, and nothing happens if they have not. If only its archive file loses the number behind the name, the time stays: a [new reading](documents.md#reading-a-document-again) that was interrupted can leave such a number, and the document has not changed.

These changes do not move files, as in v3.6.3. The next change of a document or [the command](#all-documents-at-once) does it:

- a new name of a tag, a correspondent, a document type, a custom field or a user
- the deletion of a custom field or a user
- a new `PAPERLESS_FILENAME_FORMAT`

A new template of a storage path moves the files of all its documents, one after the other. The answer does not wait for them, and a server that stops goes on with them at its next start. If only the rule or the owner of the storage path changes, no file moves.

The deletion of a tag, a correspondent or a document type is different in v3.6.3: the files keep the name of the label until the next change of the document. In Depaper they move at once, in the background. Otherwise the path would still have the name of a label that is gone, and nobody would know anymore that this name was hidden from the owner of the document. One case is left: if a label is hidden from the owner, gets another name, and is shared with them after that, the path shows its earlier name until the next change of the document.

Documents in the trash keep their files where they are. If one of their labels is deleted meanwhile, nobody sees the path of these documents until they are back from the trash and their files have moved.

The answer to a change comes when the files have their new names, so the technical details of the document have the new path. It waits at most five seconds for this, for example while another process works in the media folder, and the server moves the files afterward. A change of more than 200 documents does not wait at all. Until a file has moved, downloads and searches work as before, and the details do not show the path. If a document changes again in this time, its files get the name for the last change.

The history of a document has no entry for a new name, as in v3.6.3.

A name with a number, such as `Invoice_01.pdf`, stays as long as the plain one belongs to another file. When it is free, the document gets it at its next change. Until then nothing about it changes, also if other documents with this title come and go.

A folder that is empty afterward goes away. Folders with anything else inside stay.

### If a file cannot move

A title such as `..`, or a mistake in the template, gives the files their default name, as for a new document. In the following cases, the files stay where they are. The change is saved in any case. The files keep their old names, the log has the document and the reason, and the next change of the document or the command tries it again. If a file is missing, the server also looks again every hour, because it can come back. The document works as before. Its details do not show the path until then, because the old name can have a text that somebody has removed.

- A file is not at its place. But if the right file is at the new place already, for example because somebody has moved it by hand, only the database changes.
- The old data of paperless-ngx is there, and the file has another content than the one that Depaper knows. It can belong to a document of paperless-ngx. Without old data, nobody else gives files these names. So a file that somebody has replaced by hand moves with its new content.
- Depaper has no permission for the folder, or the name is too long. This includes the limit of 1,024 characters.
- The process for the templates does not start, or needs too much time or memory. The template can be a good one.
- A file at the new place appeared a moment ago. No file is ever replaced.
- The database refuses something about this document. The server goes on with the other documents.

If nobody can move a file now, for example because the database is away, its disk is full, another program holds the lock of the media folder, or the disk or network share of this folder is away or cannot be written, all marks stay. The server tries it again after a minute. Then the pauses double, up to an hour. Changes of more documents in this time do not make the pauses longer. When the files of one document could move, the server looks at all others at once.

### All documents at once

```sh
document_renamer
```

This [command](commands.md) gives the files of all documents the names that they should have now, for example after a new format. It can run beside the server, and it can be stopped at any time. At the end it says how many documents have new names and how many could not get them. The log has the reasons, and the exit code is 0 in both cases, as in v3.6.3. A second run changes nothing. If a number between others is free, the file with the highest one gets it, so all others keep their names. `--no-progress-bar` leaves out the lines about the progress.

Make a backup before the first run with a new format. The names are the only thing that changes, but a mistake in a format gives a wrong name to every file, or the default one.

### A stop at any moment

The path in the database leads to the right file at every moment, also if the server is killed:

1. The transaction that changes the document writes a mark into `depaper_unfinished_moves`. So no change is forgotten.
2. The server takes the lock of the media folder, looks for free names, checks that each file is the known one, and writes the old and the new names into the note of the document.
3. Each file gets its new name **beside** the old one. Both names lead to the same file, and no data is copied. The file system refuses a name that is taken, so nothing is replaced.
4. One transaction writes all new paths of the document.
5. The old names go, then the folders that are empty, then the note.

| The server ends | Then |
| --- | --- |
| before the end of step 1 | nothing has changed |
| after step 1 | the next start finds the mark and moves the files |
| after step 2 or 3 | the database still has the old names. The next start takes the new ones away and begins again. |
| after step 4 | the database has the new names. The next start takes the old ones away. |

Some file systems cannot give a file two names, for example exFAT and many network shares. Linux also refuses a second name for a file of another user. Then the file is renamed in step 3, in a way that fails if the new name is taken. Between this and step 4, the note leads to the file. Everything that reads a file follows it.

A file that somebody reads in this moment is sent completely. A removal of the document for good, while its files move, takes the files under all their names.

Each start and each hour, the server looks for marks and notes that are left. A note goes only when the server has seen the right file at the place that the database has. If the file is not there, for example because a backup is still on its way back, the note stays, and the log has both names once.

Depaper takes a file away only if it is sure whose file it is. So these files stay:

- **A probable copy.** A stop in the middle of a move to another disk, or a backup that does not know files with two names, can leave the same file twice. The second one stays until the document is gone for good, and the log names it at each start. You can delete it.
- **A file that somebody changed by hand** between a kill and the next start. Then nothing proves that it is the right one. The note stays, the files of this document keep their names, and the log has both. Readers still get the file, except beside an old installation, where it could be the file of another document.

### Beside an old installation

After a takeover, paperless-ngx v3.6.3 still knows the files by their old names, and the [way back](decisions/takeover.md#the-way-back) needs them. So a file has both names as long as the old data is there: Depaper uses the new one, and the old one stays for v3.6.3. This needs no space, because both are the same file. Some programs for backups store such a file twice.

When the old data is gone, the old names go with the next start of the server, or within an hour.

If you work with paperless-ngx again and then return, it can have renamed or deleted its files. Depaper notes all names of a file, also its own former one, so none is left when you delete the document for good. A document that you deleted in paperless-ngx is still in Depaper if its files have new names. The log of the next start names these documents, and `depaper old-database report` lists them. Delete them in Depaper too if nobody should have them.

If the file system cannot give a file two names, the files from the takeover keep their old names until the old data is gone. The log says this once after each start, and `document_renamer` says how many documents wait.

## Try a template

`POST /api/storage_paths/test/` shows the name that a template gives to a document, and changes nothing. [Make a request](api.md#make-a-request) explains `api` and `$server`:

```sh
api --header 'Content-Type: application/json' \
    --data '{"path": "{{ created_year }}/{{ title }}", "document": 12}' \
    "$server/api/storage_paths/test/"
```

The answer is a text such as `"2024/Invoice.pdf"`. It is `null` if the template has a mistake or leads out of the folder, and `""` if it gives no name. The user needs the permission to view documents, and must be able to see this one. A correspondent, type, tag, storage path, owner or custom field that this user may not see counts as missing, so the name can be another one than the stored one. The preview does not look for a free name, and does not check the length.

The dialog for a storage path in the web interface shows this name for a document that you choose there.

The start of the server also tries `PAPERLESS_FILENAME_FORMAT`, and the log names a mistake.

## Variables

| Variable | Value | Without a value |
| --- | --- | --- |
| `title` | the title | empty |
| `correspondent`, `document_type` | the name | `none` |
| `tag_list` | the names of the tags in alphabetical order, with commas between them | empty |
| `tag_name_list` | the same as a list | an empty list |
| `asn` | the archive serial number | `none` |
| `created`, `added` | a date as `2024-03-15` | |
| `created_year`, `created_year_short` | `2024`, `24` | |
| `created_month`, `created_month_name`, `created_month_name_short` | `03`, `March`, `Mar`, always in English | |
| `created_day` | `15` | |
| `added_year` to `added_day` | the same for the day of the import, in the time zone of the server | |
| `owner_username` | the user name of the owner | `none` |
| `original_name` | the name of the uploaded file without its extension | `none` |
| `doc_pk` | the number of the document with seven digits | |
| `custom_fields` | the custom fields by their names, each with `type` and `value` | an empty map |
| `document` | everything about the document, see below | |

`document` has `id`, `pk`, `title`, `content`, `page_count`, `created` (a date), `added` and `modified` (times in UTC), `archive_serial_number`, `mime_type`, `checksum`, `archive_checksum`, `filename`, `archive_filename`, `original_filename`, `owner` (`id`, `username`), `tags` (a list with `id` and `name`), `correspondent` and `document_type` (`id`, `name`), and `storage_path` (`id`, `name`, `path`). Something that is missing is `None`.

The value of a custom field is a text, a number, `True` or `False`, a date, the label of a choice, a list of document numbers, or `None`. A field that the document does not have is unknown, and to use something unknown is a mistake, also in a condition. So ask for a field with a filter, `{{ custom_fields | get_cf_value('Year', 'no year') }}`, or look for it first, `{% if 'Year' in custom_fields %}`. For one unknown name, `default` helps: `{{ document.correspondent.name | default('nobody') }}`.

An unknown value can be in a list, and `{{ [document.correspondent.name, title] | select('defined') | join(' ') }}` leaves it out. But `document.correspondent.name in tag_name_list` is a mistake if the document has tags and no correspondent. Write `correspondent in tag_name_list`.

A missing value is more than the text `none`. It is false in a condition, so `{% if correspondent %}` works. It equals both `'none'` and `'-none-'`, and filters see `-none-`. `string`, `format`, and a `truncate` that has nothing to cut give the missing value back. After every other filter, for example `lower` or `trim`, it is the ordinary text `-none-`. With `PAPERLESS_FILENAME_FORMAT_REMOVE_NONE=true`, it disappears from the name, together with a folder that would have only this name.

## Language

The language is [Jinja](https://jinja.palletsprojects.com/en/stable/templates/) with the values and methods of Python.

- **Blocks:** `if`, `for` with `else`, `break` and `continue`, `set`, `with`, `macro`, `call`, `filter`, `raw` and comments.
- **Functions:** `range`, `dict`, `namespace`, `cycler`, `joiner`.
- **Filters of Jinja:** all except `random`, `urlize` and `xmlattr`.
- **Filters for documents:**

  | Filter | Effect |
  | --- | --- |
  | `custom_fields \| get_cf_value('Name', 'default')` | the value of a field. Without the field or its value: the default, or `None` |
  | `created \| datetime('%Y/%m')` | a date, a time or a text such as `2024-03-15` with the codes of `strftime` |
  | `document.created \| localize_date('d. MMMM yyyy', 'de_DE')` | a date in a language. The format is `short`, `medium`, `long`, `full` or a [pattern of Unicode CLDR](https://www.unicode.org/reports/tr35/tr35-dates.html#Date_Field_Symbol_Table) |
  | `title \| slugify` | lower case and ASCII, with hyphens between the words. `slugify(true)` or `slugify(allow_unicode=true)` keeps the letters that are not ASCII |

- **Methods of texts:** `capitalize`, `casefold`, `center`, `count`, `encode`, `endswith`, `expandtabs`, `find`, `format`, `format_map`, `index`, all that begin with `is`, `join`, `ljust`, `lower`, `lstrip`, `maketrans`, `partition`, `removeprefix`, `removesuffix`, `replace`, `rfind`, `rindex`, `rjust`, `rpartition`, `rsplit`, `rstrip`, `split`, `splitlines`, `startswith`, `strip`, `swapcase`, `title`, `translate`, `upper` and `zfill`. The operator `%` works too: `{{ '%05d' % document.id }}`.
- **Methods of lists:** `append`, `clear`, `copy`, `count`, `extend`, `index`, `insert`, `pop`, `remove`, `reverse` and `sort`.
- **Methods of maps:** `clear`, `copy`, `get`, `items`, `keys`, `pop`, `popitem`, `setdefault` and `values`. As in v3.6.3, `update` is a mistake.
- **Methods of dates and times:** `ctime`, `date`, `isocalendar`, `isoformat`, `isoweekday`, `replace`, `strftime`, `time`, `timestamp`, `toordinal` and `weekday`, and the parts such as `year` and `hour`.

A template sees nothing except the values of its document. It can change a list for itself, for example with `{% set _ = names.append(tag) %}`, but never the document. It cannot read files or load other templates, so `include`, `import` and `extends` are mistakes, and so are names with an underscore at the beginning.

The old form with single braces, `{created_year}/{title}`, still works in `PAPERLESS_FILENAME_FORMAT`. The log of each start shows the new form. The test of a template does not know the old form and takes it as an ordinary text.

### Limits

A template has at most 16 KB, and its text at most 64 KB. It has a number of steps for its loops and for the texts and lists that it makes. The same template needs the same steps on a slow and on a fast computer, so the load of the server does not change a name.

Depaper runs templates in a process of its own. The system ends it if one template needs more than 256 MB of memory or 5 seconds of the processor. An ordinary template needs a small part of both. A document whose template is stopped gets its default name, and the log has the reason.

One user can try one template at a time, and all users together two. Further ones wait. Imports never wait for them.

Whole numbers have up to 128 bits.

## From the text to the name

1. In `title`, `correspondent`, `document_type`, `tag_list` and the custom fields, the characters `/ \ : * ? " < > |` and control characters become a hyphen, and spaces and points at the end go away. Names that Windows reserves, such as `con`, get an underscore. A value has at most 255 bytes. All other variables stay as they are, so a `/` in `original_name`, `owner_username`, `tag_name_list` or `document.title` makes a folder.
2. Line breaks go away, and so do spaces at the begin and the end of each folder. Letters with accents get their composed form (NFC).
3. Empty folders and `.` go away. `..` as a folder is refused.
4. The extension comes from the type of the content, and is always `.pdf` for the archive file.
5. If something has this name already, the next free one of `Invoice_01`, `Invoice_02` and so on is used. The original and the archive file look for themselves, so `Invoice.png` can have the archive file `Invoice_02.pdf`.

A name is taken if anything in the folder has it, also a broken link. It is also taken as long as anything else knows it, even if the file is missing:

- a document or one of its versions, also in the trash
- an import or a removal that is not finished, for example because the server was stopped
- the [database of an old installation](decisions/takeover.md#files-that-both-programs-name)

So no file is ever replaced, a file that comes back from a backup finds its place free, and an old removal never takes the file of a new document. `crates/core/src/document/holders.rs` has this rule for the code. If Depaper cannot read the old database, it takes default names, and the log says so.

Some disks do not distinguish `Invoice` and `INVOICE`, for example those of a Mac and many network shares. The second document gets a number there. Where the disk distinguishes them, both documents get their names, as in paperless-ngx. Only the list of files in the folder shows this. If the file of the first document is missing, or if Depaper cannot read the folder, the second one gets a number too. The same holds for `ß` and `ss`, for the two Unicode forms of a letter, and for characters that nobody sees.

Each folder has at most 255 bytes, and the complete name at most 1,024 characters. A letter with an accent has two bytes in most cases, and other characters up to four. A folder that is a symbolic link is refused, because the files would leave the media folder. To keep the documents on another disk, mount it.

Some file systems refuse more characters, for example `?` and `:` on exFAT and on some network shares. If the file system does not take a name, the document gets its default name, and the log has the reason.

A letter such as `ü` has two forms in Unicode: one character, or a `u` with a mark behind it. They look the same, but most file systems on Linux take them for two names. A copy through macOS can change the form. If the folder of a name is there only in the other form, the document gets its default name, and the log names the folder. Rename the folder then, for example with `convmv`. Depaper does not use the folder as it is, because its older documents need the form that the database has. After you rename the folder for them, the new documents would be missing.

## Differences from paperless-ngx

| Template | Depaper | paperless-ngx v3.6.3 |
| --- | --- | --- |
| a title with the text `-none-` | keeps it | writes `none` |
| `lipsum()`, `random`, `urlize`, `xmlattr` | are not there. A random name would change with each save. | are there |
| whole numbers above 128 bits | are a mistake | have no limit |
| a list or a map that is inside itself, or has a `namespace` inside | is a mistake | works |
| a list or map that changes: `loop.last` of a loop that goes through it, and the results of `keys()`, `items()` and `values()` from before the change | do not know the change | know it |
| `{{ document }}` as a whole, with a correspondent, type or storage path | writes their names | writes texts from the inside of the program |
| the name of a month or day outside a date (`LLL`, `LLLL`, `ccc`, `cccc` in `localize_date`) | is always in the language of the template | can be in the language of a date that the same process has written before. With Japanese before it, this changed 785 of 2,680 dates, in 40 languages. |
| `v` and `V` in `localize_date`, for the name of a time zone | are a mistake | give the text `Unknown Region (UTC) Time` in the language, because all times are in UTC |
| `strftime('%s')` | the seconds since 1970 | are wrong by the time zone of the installation |
| `truncate` with a list, `'\N{EN DASH}'` in a text | a mistake, and the text as it is | the list if it is short, and the character |
| `pprint` of a map | the order of the map | sorted, and long values in several lines |
| a name that the file system does not take, for example because it is too long | the document gets the default name | the import fails |

A name that differs does not harm the documents that you take over. Depaper reads their files under the names that they have.

## Development

[The decision record](decisions/file-names.md) has the reasons. `crates/file-names` has the language and the rules, without a database and without files. Its tests compare it with Jinja2 3.1.6, with Babel 2.18.0 and with answers of v3.6.3, and `comparison/cases/file-names.yaml` sends more than 200 templates to both programs. `crates/file-names/data/README.md` says where the names of months and days come from and how to renew them. `crates/core/src/document/naming.rs` brings the values of a document, and looks for a free name.

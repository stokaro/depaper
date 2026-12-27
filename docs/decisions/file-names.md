# Templates for file names

Issues: [#138](https://github.com/stokaro/depaper/issues/138), [#139](https://github.com/stokaro/depaper/issues/139), [#140](https://github.com/stokaro/depaper/issues/140), [#98](https://github.com/stokaro/depaper/issues/98). Date: 2026-12-25.

Approval: the owner asked on 2026-12-24 to work through the backlog, the record follows the recommendations of the issues, and the owner gives feedback after a test of the whole result.

[file-names.md](../file-names.md) describes the result for users.

## Decision

The language runs on [`minijinja`](https://github.com/mitsuhiko/minijinja) (Apache-2.0), with filters, methods and operators of our own in `crates/file-names`. The names of months and days are a table in this repository.

A template gives the same name as in paperless-ngx v3.6.3, because people have thousands of files with such names. So the library alone is not enough:

- It has no way to change an operator from outside. `'%05d' % asn` and a missing correspondent that equals `none` need that. So one module, `src/template/engine.rs`, uses the part of the library that has no stable interface. The version is exact, and the module has the steps for an update.
- Its own filters write texts, numbers and lists in another way than Python. So the engine starts empty, and the crate has each function that a template can use.

| Alternative | Reason against it |
| --- | --- |
| `minijinja` with its own filters | other texts for numbers, lists and dates than Python |
| Python | a second language and its libraries in the image, only for the names |
| a parser of our own | much more code, and only the operators need it |

**The texts of workflows** ([#130](https://github.com/stokaro/depaper/issues/130)) use the same language, the same process and the same limits, with [variables of their own](../workflows.md#placeholders). A second crate would have copied most of this one. `crates/file-names/tests/data/workflows.jsonl` has 279 answers of a running v3.6.3: the text that its webhook sent, or that nothing came.

## Limits

A template is a small program, and everybody who may change a storage path can write one. It must not slow down the server for the others, or end it. Two limits work together.

**Steps.** One template has 500,000 steps. `minijinja` counts one for each instruction, and one for each 64 bytes that a function gives back. The functions of the crate add what they read. The count has the same result on each computer, so a busy one does not change a name. But it cannot be exact: a single call can go through a long list many times, or make a large text for a moment.

**A process.** So the templates run in a child process, with limits of the system: 256 MB of memory and 5 seconds of the processor for each template. This is the emergency stop. It ends the process, and not the server. macOS has no limit for the memory, so only the steps and the time count there. The document gets its default name, and the next template gets a new process. The process gets the values that the template may see, and no settings and no connection to the database.

An earlier draft counted every byte and ran in the server. That needed a count in each function, and one that is forgotten or wrong is enough to stop the server. A review found three such places.

A process costs little here. It is the program of the server itself, and one process can give many names. On an arm64 computer, its start takes about a millisecond, and then 1,000 names take 9 to 18 milliseconds together. So an import starts a process for its one name, and the work that renames many documents uses one process for all of them. Each template still has limits of its own.

`crates/child` starts such processes, for the templates and for the work on documents. A user can test one template at a time, and all users together two. An import does not need one of these places.

## Names of months and days

`crates/file-names/data/dates.txt` has them for 1,082 locales, from Unicode CLDR 47 through Babel 2.18.0. ICU4X was the alternative. It has other versions of the CLDR, and it chooses patterns itself. The search for [dates on the paper](../imports.md#the-date-on-the-paper) takes the names of the months from the same table.

The table does not follow new versions of the CLDR. They change short names, spaces and dots, and each change would move files of people who changed nothing. [Its page](../../crates/file-names/data/README.md) has the licenses and the script that writes it.

## Names that are almost the same

An administrator can move the media folder to a Mac or to a network share. `Rent.txt` and `rent.txt` are one file there. If Depaper compared the paths exactly, the removal of the first document would delete the only file of the second one. So two names count as the same if some file system takes them for one: without regard to case, to `ß` and `ss`, to the Unicode form, and to characters that nobody sees. This holds for documents, for the notes of imports and removals, and for the old database.

Linux keeps both files, and there the rule alone would be too strict. The file of a removed document would stay forever, and a new document would get another name than in v3.6.3. So Depaper looks at the list of the folder. If it has both names, they are two files. In doubt they are one, and the file stays. The number of a file is no proof, because some network disks invent one for each name.

SQL cannot compare names in this way. So each path has a [number](../database-tables.md#main-choices) in the database, which Depaper calculates from its common form. The question comes with each import, with each removal, and with each change of a document. Measured with 100,000 versions on an arm64 computer, with the median of 50 questions:

| | SQLite | PostgreSQL 18 | MariaDB 12.3 |
| --- | --- | --- | --- |
| who has this name | 0.01 ms | 0.1 ms | 0.04 ms |
| who has one of these 150 names | 1.1 ms | 1.4 ms | 1.7 ms |
| the same without the numbers, because Depaper reads all paths | 300 ms | 250 ms | 320 ms |
| the first start after the update, which calculates the numbers | 4.7 s | 6.5 s | 3.8 s |

PostgreSQL needs 10 ms for a question until it has its statistics about the new numbers. It makes them by itself.

## New names for stored files

A path in the database and a file on the disk cannot change in one step. A person can have the only copy of a document here, so the server can be killed at each moment, and the database still leads to the file.

**Both names for a moment.** The file gets the new name as a second link, then the database changes, then the old name goes. So there is no moment without a name that the database knows. The link fails if the name is taken, also if another server has taken it a moment ago, so nothing is replaced.

| Alternative | Reason against it |
| --- | --- |
| rename first, then the database | after a stop in between, the database has a path without a file |
| the database first, then rename | the same, the other way around |
| copy, then the database, then remove | needs the space of the file, and time for each byte |

Some file systems have no links, and Linux refuses one for the file of another user. Depaper decides this for each file by the error of the system, and not once for the disk. Such a file is renamed before the database changes. The note has both names, and whoever opens a file follows it. The rename also fails if the name is taken.

**A mark in the transaction of the change.** `depaper_unfinished_moves` has a row for each document that somebody has to look at. The change of the document and its mark are one transaction, so a stop between them is impossible. The files move without an open transaction, because SQLite has only one writer, and an import would wait for the disk.

**The answer waits, but not long.** People and scripts expect the new path after a `PATCH`, as in v3.6.3. A change of 10,000 documents cannot wait for all of them, and another process can hold the media folder. So a request waits five seconds at most, for all of its documents together, and not at all for more than 200.

**Many documents at once.** The marks of a change are one statement. The worker then moves the files in turns of half a second. Each turn takes the lock of the media folder, and between two turns, an import can store its files, and a smaller change goes first. Meanwhile a download finds the file through the path or the note, the search works, and the details of a document do not show its path. If somebody changes a waiting document again, it gets a new mark, and its files move once, to the name for its last state.

Measured with a debug build on a busy arm64 computer, with 5,000 documents that have two files each. Another client read and changed documents all the time:

| | SQLite | PostgreSQL 18 | MariaDB 12.3 |
| --- | --- | --- | --- |
| the marks for all documents | 4 ms | 15 ms | 13 ms |
| all files have their new names | 35 s | 51 s | 50 s |
| a download meanwhile: median and longest | 0.5 and 6 ms | 0.8 and 5 ms | 1.3 and 15 ms |
| a change of one document meanwhile, with the move of its files | 0.9 and 1.7 s | 1.1 and 2.3 s | 1.0 and 2.2 s |
| the wait of an import for the lock of the folder | 0.4 and 1.3 s | 0.6 and 1.9 s | 0.8 and 1.9 s |

So 10,000 documents need one to two minutes.

A turn reads the notes about moves only once, because 100,000 marks are in the same table. Only the holder of the lock writes such a note, so they cannot get a new name meanwhile. The names of documents, imports and removals can change, so the turn asks for them each time it looks for free names.

The deletion of a correspondent with 100,000 documents was measured in the same way, for seven minutes. Four clients listed, changed, downloaded and uploaded documents. The values are the median and the longest one. The last two columns have `document_renamer` in place of the deletion:

| | SQLite | PostgreSQL 18 | SQLite, renamer | PostgreSQL 18, renamer |
| --- | --- | --- | --- | --- |
| documents with new names in one second | 106 | 53 | 147 | 55 |
| a list meanwhile | 0.06 and 0.4 s | 0.04 and 0.4 s | 0.05 and 0.2 s | 0.09 and 0.3 s |
| a download meanwhile | 5 ms and 1.5 s | 4 ms and 0.3 s | 4 ms and 1.5 s | 3 ms and 0.2 s |
| a change of one document meanwhile, with the move of its files | 1.5 and 3.6 s | 1.4 and 4.8 s | 0.3 and 5.0 s | 0.4 and 2.4 s |
| an upload, until the document is there | 0.2 and 2.1 s | 0.5 and 4.2 s | 0.4 and 5.3 s | 0.4 and 3.0 s |

So 100,000 documents need 11 to 32 minutes at this speed. Nobody waits so long that the worker needs a pause between its turns.

**The second modification time.** `modified_at` changes when the files have moved, perhaps after the answer. Nobody else has changed the document, so this must not look like it. The database has the time before the move, and a client that sends that one as `unchanged_since` gets no conflict. The page of a document compares the values of the fields and not the time.

**The deletion of a label.** It marks the documents of the label in its transaction, for a tag, a correspondent and a document type, alone or with many. v3.6.3 moves files only at the next change of each document, except for a single storage path, where it moves them at once. Depaper has one rule for all of them. The reason is privacy: the owner of a document does not see its path as long as it has a label that is hidden from them. After the deletion nobody knows anymore that the label was hidden, and the path still has its name. The mark hides the path until the files have moved. A new name of a label moves nothing, as in v3.6.3, because the label is still there and says who may see it.

**The change of a storage path.** A new template or a new name of a storage path marks all its documents, in the same transaction. The name counts because a template can use `{{ document.storage_path.name }}`, and v3.6.3 moves the files after a new name too. The files move after the answer, because a storage path can have 100,000 documents. In v3.6.3, a change of the rule or the owner starts the moves as well. No name of a file depends on these two, so Depaper moves nothing then. A document that gets the storage path in the same moment waits for this transaction or comes before it, so it never keeps a name of the old template.

**A change during an import.** An import makes the name of its files before the database has the document. A new template or the deletion of a label cannot find the document then, so nobody would mark it, and the path could have the name of a label that is gone. So the transaction that creates a document marks it too, and the worker looks at its name once more. It costs one more look for each import.

**A template is tried before it is saved**, with an invented document that has every value. A mistake, an unknown variable and a way out of the folder are refused, as in v3.6.3. An empty name is not, because a template can be for some documents only. v3.6.3 also refuses `{{ custom_fields['State'].value }}` without a condition or a filter that helps a document without this field. Depaper accepts it, and a document without the field keeps its default name. A template from an old installation stays as it is, also if Depaper refuses it, until somebody writes another one.

**A text that is no name.** `..`, an empty text or a mistake in the template give a stored file the default name, as in v3.6.3 and as for a new file. Only a name that is too long leaves the file where it is.

**Failures.** A change never fails because of a file. The mark goes, so that a document with a permanent problem does not come back at each start. The next change or `document_renamer` tries it again. A missing file is an exception: a disk can be away for a moment, and a backup can come back slowly. So the mark stays, the server looks again every hour, and the log says it once. If the media folder has no file at all, every document would have this problem, so all of them wait. All of them also wait after an error of the disk, such as `EIO` or `ESTALE` of a network share, a full disk, or one that cannot be written. But a disk can have a bad place under one file. So if the same document has such an error again, and the folder is there, only this one waits.

**A note stays until the file is seen.** Without links, a file can have only its new name while the database has the old one. Then the note is the only way to it. So "neither name is there" never ends a note. It goes when the right file is at the place that the database has, and before that Depaper brings the file there if it can. "Right" means the same number, size and time, or the same checksum. The note has the checksum of the file that is really there, also if somebody has changed it by hand before, because some disks give each file a new number at the next mount. The price: if somebody changes a file by hand between a kill and the next start, its note stays, and its files keep their names. The log says where the other file is. In an installation without old data, a reader still gets this file, as every other file that somebody has changed.

**Whoever asks for a file by its content knows all its names.** The settings can lead the consumption folder to a folder that a template has made. A file of the archive can stand there under its new name while the database still has the old one, or under an old name that has to stay. So the import and the worker that deletes an imported file compare the folder with the names in the notes too. Otherwise they would take the file for a copy and delete it.

**Whoever reads a file by its path asks again afterward.** qpdf opens a stored PDF by its path, and more than once, when somebody changes its pages. Meanwhile the file can get another name, and its old name can go to the file of another document. So the result counts only if no file has moved until the end. Otherwise qpdf works again with the new paths. Without a look at the database, it compares the file at each path before and after the work. If a version or a document is gone, its old name can have the file of another document too, so the operation ends without a result. The transaction that adds the new files asks for each version once more, and one in the trash counts as gone. A download that finds its file through a note asks for the note again when the file is open, for the same reason.

**A document that becomes a version of another one gives it the notes too.** `merge_as_versions` gives the files to the other document in one transaction, and so it does with the row in `depaper_unfinished_moves`. Without that, nobody would find a file that has only its new name. The operation holds the lock of the media folder meanwhile, so nobody is in the middle of a move.

**When a file goes.** Two documents can have the same file, for example after a second import. So the same content never says whose file it is. After a move, or after a stop, Depaper takes a file away only if all of this is true:

- It has just seen the right file at the place that the database has for this document.
- The other name is a second name of the same file, or the very file that the note knows, or a copy on another disk. On one disk, a move never leaves two files with the same content, so nothing goes there because of its content.
- No other document, no import and no note has the other name. Names that differ only in case or in the Unicode form count as one, unless the folder shows that it keeps both.

Otherwise the file stays, and the log names it. A file too much is harmless. If it has the same size, it is probably a copy, and the document keeps its name in `old_names`. So the trash removes it together with the document, if the content is the same and nobody else has the name. A document that somebody deletes for good must not stay on the disk. The first form of this code had only the first point and compared contents. On a FAT disk with two equal documents, a stop at the wrong moment could delete the only file of one of them.

The names of one turn also have to be different in this sense. If two documents want `Rent` and `rent`, the second one waits for the next turn. Then the folder can say whether it takes both.

A problem with one document never stops the others. `Error::concerns_all` in `crates/core/src/error.rs` decides this in one place, also for the files of removed documents, of ended imports and of the consumption folder. Only errors that every document would meet stop the work for a while: a lost connection, a database that is away, has too much to do or has no space, an old database that does not answer, a disk that is full or away, and a media folder that is empty or that nobody can lock. After every other error, the server looks at the documents one by one. If the connection ends while the database answers others, it tries this document three more times. The bad one keeps its names, the log says why once, and the work goes on. If the database does not even take this, the server leaves the document alone until its next start or its next change.

**Numbers.** With 5,000 documents of the same title, a gap in the numbers must not move thousands of files. So `document_renamer` gives it to the file with the highest number. v3.6.3 gives it to the next one in the order of the documents, and then the gap goes on. The names in the folder are the same in the end, and only their documents can differ.

[takeover.md](takeover.md#new-names-for-files) has the rules for an installation with the data of v3.6.3.

## Where Depaper differs on purpose

- `lipsum`, `random`, `urlize` and `xmlattr` are left out. The first two give a new name at each save, and nobody needs HTML in a file name.
- A template can change a list or a map with the methods of Python, as in v3.6.3, because people collect names with `append`. The issue assumed that such calls fail. The change ends with the template. A list cannot be inside itself. Each function that goes through a list would need a check for it, and no name needs such a list.
- A title with the text `-none-` keeps it. In v3.6.3 it counts as a missing value.
- Whole numbers have at most 128 bits.
- `LLLL` and `cccc` are always in the language of the template. In v3.6.3 they can have the language of a date before it.
- An import never fails because of a name. If the file system does not take the name, the document gets its default name. This also holds if it refuses the name only at the last step, when the complete file gets it.
- A folder that is there only in another Unicode form is not used, see [file-names.md](../file-names.md#from-the-text-to-the-name).
- The test of a template shows only what the user may see. In v3.6.3, it shows the names of hidden correspondents, types, tags, paths and owners.
- A name that a document of an [old installation](takeover.md#files-that-both-programs-name) has is never given to a new file.

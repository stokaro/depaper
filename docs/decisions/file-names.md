# Templates for file names

Issues: [#138](https://github.com/stokaro/depaper/issues/138), [#139](https://github.com/stokaro/depaper/issues/139), [#98](https://github.com/stokaro/depaper/issues/98). Date: 2026-12-25.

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

## Limits

A template is a small program, and everybody who may change a storage path can write one. It must not slow down the server for the others, or end it. Two limits work together.

**Steps.** One template has 500,000 steps. `minijinja` counts one for each instruction, and one for each 64 bytes that a function gives back. The functions of the crate add what they read. The count has the same result on each computer, so a busy one does not change a name. But it cannot be exact: a single call can go through a long list many times, or make a large text for a moment.

**A process.** So the templates run in a child process, with limits of the system: 256 MB of memory and 5 seconds of the processor for each template. This is the emergency stop. It ends the process, and not the server. macOS has no limit for the memory, so only the steps and the time count there. The document gets its default name, and the next template gets a new process. The process gets the values that the template may see, and no settings and no connection to the database.

An earlier draft counted every byte and ran in the server. That needed a count in each function, and one that is forgotten or wrong is enough to stop the server. A review found three such places.

A process costs little here. It is the program of the server itself, and one process can give many names. On an arm64 computer, its start takes about a millisecond, and then 1,000 names take 9 to 18 milliseconds together. So an import starts a process for its one name, and the work that will rename many documents (#140) can use one process for all of them. Each template still has limits of its own.

`crates/child` starts such processes, for the templates and for the work on documents. A user can test one template at a time, and all users together two. An import does not need one of these places.

## Names of months and days

`crates/file-names/data/dates.txt` has them for 1,082 locales, from Unicode CLDR 47 through Babel 2.18.0. ICU4X was the alternative. It has other versions of the CLDR, and it chooses patterns itself.

The table does not follow new versions of the CLDR. They change short names, spaces and dots, and each change would move files of people who changed nothing. [Its page](../../crates/file-names/data/README.md) has the licenses and the script that writes it.

## Names that are almost the same

An administrator can move the media folder to a Mac or to a network share. `Rent.txt` and `rent.txt` are one file there. If Depaper compared the paths exactly, the removal of the first document would delete the only file of the second one. So two names count as the same if some file system takes them for one: without regard to case, to `ß` and `ss`, to the Unicode form, and to characters that nobody sees. This holds for documents, for the notes of imports and removals, and for the old database.

Linux keeps both files, and there the rule alone would be too strict. The file of a removed document would stay forever, and a new document would get another name than in v3.6.3. So Depaper looks at the list of the folder. If it has both names, they are two files. In doubt they are one, and the file stays. The number of a file is no proof, because some network disks invent one for each name.

SQL cannot compare names in this way. So each path has a [number](../database-tables.md#main-choices) in the database, which Depaper calculates from its common form. The question comes with each import, with each removal, and later with each change of a document (#140). Measured with 100,000 versions on an arm64 computer, with the median of 50 questions:

| | SQLite | PostgreSQL 18 | MariaDB 12.3 |
| --- | --- | --- | --- |
| who has this name | 0.01 ms | 0.1 ms | 0.04 ms |
| who has one of these 150 names | 1.1 ms | 1.4 ms | 1.7 ms |
| the same without the numbers, because Depaper reads all paths | 300 ms | 250 ms | 320 ms |
| the first start after the update, which calculates the numbers | 4.7 s | 6.5 s | 3.8 s |

PostgreSQL needs 10 ms for a question until it has its statistics about the new numbers. It makes them by itself.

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

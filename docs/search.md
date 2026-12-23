# Search

`GET /api/documents/` finds documents with the parameters `text`, `title_search` and `query`. The answers come from a full-text index in the data folder. The library [Tantivy](https://github.com/quickwit-oss/tantivy) writes the files, and the crate `depaper-search` decides what is in them and what a query means. [search-engine.md](decisions/search-engine.md) has the reasons.

The index is a copy. The database is always right, and the index can be deleted at any time.

## What a search finds

| Parameter | Meaning |
| --- | --- |
| `text` | Each word is somewhere in the title or in the text, also inside of a longer word. |
| `title_search` | The same for the title only. |
| `query` | The [query language](#query-language). It can narrow the result of the other two. |

- Upper and lower case and accents do not matter. `ß` is the same as `ss`, and `æ` as `ae`.
- `text` and `title_search` take all other characters as they are. `A-13/B` finds this text, and `*` finds a star. If there are several words, a word that has only digits must be at the start of a word. So `number 67` finds `6789`, and `number 78` does not.
- `query` finds whole words in all forms that the search language knows. `invoices` finds `invoice`.
- Text without spaces, such as Chinese, Japanese and Thai, is compared in pairs of characters. A `query` needs two characters or more, and `text` finds a single one too.
- A word of more than 128 characters is only in the search of `text`.

All filters, orders and pages of the list work together with a search. Without `ordering`, the best document is the first one. The filters of a [selection](documents.md#a-selection) can have the three parameters too.

There are three limits, so that nobody can stop the server for others with a hard search:

- A search of more than 4096 characters is refused with the status 400.
- A search that needs more than 10 seconds ends, also with the status 400. Only queries with hundreds of patterns need that long.
- One user can have only half of the searches that run at the same time, and there are as many of these as the machine has cores. Whoever waits longer than 30 seconds gets the status 503 with `Retry-After`.

### Languages

`PAPERLESS_SEARCH_LANGUAGE` names the language whose word forms `query` knows. Without it, the first language of `PAPERLESS_OCR_LANGUAGE` counts. There are 18 of them. In all other languages, `query` finds only the form that the user writes, and `text` finds a part that all forms share. Another language needs a new index, and the next start builds it.

We compared 22 texts and about 150 words with v3.6.3, with English word forms. Depaper finds everything that v3.6.3 finds, and also these:

| Text | Query |
| --- | --- |
| `İstanbul` | `ISTANBUL`, `istanbul` |
| `λογαριασμός` | `λογαριασμος`, `ΛΟΓΑΡΙΑΣΜΟΣ` |
| `ещё`, `счёт` | `еще`, `счет` |
| Arabic and Hebrew with vowel signs | the same words without them |
| `Ⅳ` | `IV` |

Neither of them finds these:

| Text | Query | What helps |
| --- | --- | --- |
| `Köln`, `Müller` | `Koeln`, `Mueller` | `koln`, `muller` |
| `Krankenversicherung` | `versicherung` with `query` | `text`, or `*versicherung` |
| `发票` | `發票`, the traditional characters | nothing |
| `ひらがな` | `ヒラガナ` | nothing |
| `1.234,56` | `1234,56` | `234`, or the spelling of the document |
| `e-mail` | `email` | `e-mail` |
| `½` | `1/2` | nothing |

An IBAN is found as it is in the text. If the document has spaces in it, the search needs them too.

## Query language

The language is the one of Whoosh, as in paperless-ngx, because saved views have such queries. Input without a clear meaning is not an error: a missing bracket is there in thought, and an operator without a neighbor is a word.

| Example | Meaning |
| --- | --- |
| `water bill` | both words, in any order |
| `water OR gas`, `water NOT bill`, `(water OR gas) bill` | operators have capital letters |
| `water ANDNOT bill`, `water ANDMAYBE bill`, `water REQUIRE bill` | without the second one; the second one only improves the place in the list; the second one must be there and does not change the place |
| `"water bill"`, `"water bill"~3` | next to each other, or with at most two words between them |
| `wat*`, `w?ter`, `*house`, `[kw]ater` | patterns |
| `title:water`, `title:(water OR gas)` | only in this field |
| `created:2025`, `created:2025-03`, `created:[2024 to 2025-06]`, `added:"last week"` | a time |
| `asn:[100 to 200]`, `page_count:{5 to]` | a range of numbers. `{` leaves the end out |
| `water^2 gas` | the first word counts twice |
| `*`, `asn:*` | everything, and everything with a value |

A word without a field looks in the title, in the text, and in the names of the correspondent, the document type and the tags. The fields are:

| Field | Content |
| --- | --- |
| `title`, `content` | |
| `correspondent`, `type` or `document_type`, `tag`, `path` or `storage_path` | names |
| `notes`, `notes.user`, `num_notes` | text, name of the author, and number of the notes |
| `custom_fields`, `custom_fields.name` | values and names of custom fields. A choice counts with its label |
| `barcodes`, `barcodes.format` | |
| `original_filename`, `checksum` | of the first file |
| `asn`, `page_count` | |
| `created`, `added`, `modified` | in the time zone of the server |

`more_like_id` ([#208](https://github.com/stokaro/depaper/issues/208)), the completion of words ([#137](https://github.com/stokaro/depaper/issues/137)) and `PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD` ([#136](https://github.com/stokaro/depaper/issues/136)) are planned.

## Who sees what

The index has no permissions. For each search, the database says which documents the user can see at this moment. The search looks only at these. The score of a document also depends only on them, so it tells nothing about hidden ones.

The index has no names of labels, users and custom fields either, only their IDs. The search reads the names that the user can see. So a new name counts at once, also for 100,000 documents, and nobody finds a document by the name of a tag that is hidden from him.

One thing is left: the words of all documents are in the same lists. A search for a word in many hidden documents takes a little longer than one for a word that nobody uses. We measured less than half a millisecond for 100,000 documents.

## How the index follows the database

Each change of a document writes a stamp into `depaper_search_stamps`, in the same transaction. A stamp is a time in microseconds and only grows. Each entry of the index has the stamp of the state that it shows. So an entry is right if the two are the same, and every server can find out by itself what its index is missing. A document without a stamp counts with the time of its last change.

One task of the server keeps the index in step:

- Every two seconds, and whenever a search needs it, it looks for new stamps. It reads these documents and writes their entries.
- At the start and every five minutes, it compares all documents. This finds what the stamps cannot show, for example an older copy of the database. For 100,000 documents, it takes a fraction of a second.

A change never waits for the index and never fails because of it. The search waits: it looks for new stamps, and if there are any, it waits up to five seconds for the task. So a user finds his own change at once. If the time is over, or while many documents are missing, the answer has the documents that are there and a text in the field `search_warning`. A [selection](documents.md#a-selection) for an operation is refused then with the status 503, because nobody would see the warning.

Two servers can use one database, each with an index of its own. If they share the folder, one of them writes, and the others use its files. Their clocks may differ by a few minutes.

## A new index

The folder is `depaper-search` in `PAPERLESS_DATA_DIR`. The file `current` names the index that counts. The server builds a new one, and says why in its log, if

- there is none, or a file is damaged. The server compares all checksums at its start, and after a search met a problem;
- it belongs to another version of its form, to another search language, or to another archive.

The server works meanwhile. The search finds what the new index already has, with a warning. A stop loses at most the last ten seconds of the work, and the next start goes on.

If the server cannot write the index, for example because the disk is full, everything except the search works. The log has the reason once, and the server tries again after two seconds, later after a minute. Delete nothing by hand while the server runs, and use the command instead.

```sh
depaper document_index reindex               # build a new index beside the old one
depaper document_index reindex --if-needed   # do what the server does at its start
```

The names and the options are the ones of paperless-ngx. The server can run, and it answers with the old index until the new one is complete. `--heap-size-mb` limits the memory for new entries, 512 MB without it. `optimize` and `PAPERLESS_INDEX_TASK_CRON` have no effect, because the server does this work by itself.

One accident is not covered: if somebody makes a file of the index shorter while the server runs, the operating system can stop the server. The next start builds a new index.

The index has the texts of the documents. If the database is encrypted or on a protected disk, protect the data folder in the same way.

## Speed

We measured an archive with 100,000 documents of 2,000 words each in SQLite, on a server with 4 of its 16 cores for the program. v3.6.3 had the same texts and also 4 cores. Its numbers include the HTTP request, and the ones of Depaper do not. All searches found the same number of documents.

| | Depaper | v3.6.3 |
| --- | --- | --- |
| New index | 60 to 90 s, and the server works meanwhile | about 205 s, and then the web server starts |
| Size of the index | 0.66 GB | 2.3 GB |
| `query`, one or two words, administrator | 0.07 to 0.2 s | 0.5 to 0.75 s |
| `query`, one or two words, user who sees 1% | 0.06 s | 0.5 s |
| `query=*ba*` | 0.7 to 0.9 s | 0.8 to 1 s |
| `text`, a part of a word | 0.6 s | 1.3 to 1.9 s |
| First search after a change of a title | 0.1 s | 0.05 s, but two of five did not find the change |

A new name of a tag needs no new entries. If somebody deletes a tag that 100,000 documents have, all of them get new entries. This takes about a minute, and searches have a warning meanwhile.

The program needs up to 0.9 GB of memory while it builds the index of this archive, and less than 0.5 GB of it stays. After several complete rounds in one process, 1 GB stayed, and it did not grow further. A part of it is unused memory that the C library does not give back. With `MALLOC_ARENA_MAX=2`, less than 0.4 GB stayed.

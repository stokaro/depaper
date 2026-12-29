# Search

`GET /api/documents/` finds documents with the parameters `text`, `title_search`, `query` and `more_like_id`. The answers come from a full-text index in the data folder. The library [Tantivy](https://github.com/quickwit-oss/tantivy) writes the files, and the crate `depaper-search` decides what is in them and what a query means. [search-engine.md](decisions/search-engine.md) has the reasons.

The index is a copy. The database is always right, and the index can be deleted at any time.

## What a search finds

| Parameter | Meaning |
| --- | --- |
| `text` | Each word is somewhere in the title or in the text, also inside of a longer word. |
| `title_search` | The same for the title only. |
| `query` | The [query language](#query-language). It can narrow the result of a text or title search. |
| `more_like_id` | [Find similar documents](#similar-documents) using a document or version ID. |

- Upper and lower case and accents do not matter. `ß` is the same as `ss`, and `æ` as `ae`.
- `text` and `title_search` take all other characters as they are. `A-13/B` finds this text, and `*` finds a star. If there are several words, a word that has only digits must be at the start of a word. So `number 67` finds `6789`, and `number 78` does not.
- `query` finds whole words in all forms that the search language knows. `invoices` finds `invoice`.
- Text without spaces, such as Chinese, Japanese and Thai, is compared in pairs of characters. One character alone is found too, also inside of a longer word.
- A word of more than 128 characters is only in the search of `text`.

Filters and pages work with every search. An order applies only to a word search. Without `ordering`, the best document is the first one. The filters of a [selection](documents.md#a-selection) can use these searches too.

There are three limits, so that nobody can stop the server for others with a hard search:

- A search of more than 4096 characters is refused with the status 400.
- A search that needs more than 10 seconds ends, also with the status 400. Only queries with hundreds of patterns, or of words with [typing errors](#typing-errors), need that long. The passages with the found words have the same end time. The documents that have none by then come with an empty one, for example on a page with 100,000 documents.
- One user can have only half of the searches that run at the same time. There are as many of these as the machine has cores, but at least two. Whoever waits longer than 30 seconds gets the status 503 with `Retry-After`.

### Languages

`PAPERLESS_SEARCH_LANGUAGE` names the language whose word forms `query` knows. Without it, the first language of `PAPERLESS_OCR_LANGUAGE` counts. There are 18 of them. In all other languages, `query` finds only the form that the user writes, and `text` finds a part that all forms share. Another language needs a new index, and the next start builds it.

We compared 22 texts and about 150 words with v3.6.3, with English word forms. Depaper found everything that v3.6.3 found, and also these. The [query language](#differences-from-v363) has some differences.

| Text | Query |
| --- | --- |
| `İstanbul` | `ISTANBUL`, `istanbul` |
| `λογαριασμός` | `λογαριασμος`, `ΛΟΓΑΡΙΑΣΜΟΣ` |
| `ещё`, `счёт` | `еще`, `счет` |
| Arabic and Hebrew with vowel signs | the same words without them |
| `Ⅳ` | `IV` |

We compared the word forms with about 600 words for each of the 18 languages, and about 200 more German ones, from the [word lists of Snowball](https://github.com/snowballstem/snowball-data). In 15 languages, each word found the same documents on both servers.

- In Arabic and Greek, Depaper finds a little more. It takes `أ` for `ا`, and ignores all accents of old Greek texts.
- In Tamil, 392 words had another result. v3.6.3 finds words that have a part in common, and not all forms of the same word. Depaper finds the forms.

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
| `wat*`, `w?ter`, `*house`, `[kw]ater` | patterns for one word. `invoices*` finds `invoice` too, because each part without a wildcard can also be a base form |
| `title:water`, `title:(water OR gas)` | only in this field |
| `created:2025`, `created:2025-03`, `created:[2024 to 2025-06]`, `added:"last week"` | a time |
| `asn:[100 to 200]`, `page_count:{5 to]` | a range of numbers. `{` leaves the end out |
| `water^2 gas` | the first word counts twice |
| `-water`, `+title:water` | a sign has no effect. `NOT water` leaves documents out |
| `*`, `asn:*` | everything, and everything with a value |

A word without a field looks in the title, in the text, and in the names of the correspondent, the document type and the tags. The fields are:

| Field | Content |
| --- | --- |
| `title`, `content` | |
| `correspondent`, `type` or `document_type`, `tag`, `path` or `storage_path` | names |
| `notes`, `notes.user`, `num_notes` | text, name of the author, and number of the notes |
| `custom_fields`, `custom_fields.name` | [values and names](#notes-custom-fields-and-barcodes) of custom fields |
| `barcodes`, `barcodes.format` | |
| `original_filename`, `checksum` | of the first file |
| `asn`, `page_count` | |
| `created`, `added`, `modified` | in the time zone of the server |

### Notes, custom fields and barcodes

A word without the name of a field never looks there. `notes`, `custom_fields` and `barcodes` are short forms of `notes.note`, `custom_fields.value` and `barcodes.value`.

| Type of the custom field | What a query finds |
| --- | --- |
| choice | the label |
| date | the day as `2026-05-06`, and each of its parts |
| amount | the value with its currency, as `EUR12.34` |
| yes or no | `true` or `false` |
| number | its digits |
| link to documents | their IDs |
| text, web address | the words |

- **The two parts of a query do not belong together.** `custom_fields.name:Insurance custom_fields.value:1312` also finds a document where 1312 is the value of another field. For exact questions, and for amounts above or below a number, there is the filter [`custom_field_query`](documents.md#queries-for-custom-fields).
- A field without a value is not found by its name.
- Patterns such as `notes:zeb*`, `*` alone and ranges are refused here. `num_notes:[1 to]` finds all documents with notes.
- The format of a barcode is one word, such as `Code128` or `QRCode`. The barcodes are the ones of the newest version.
- `note:` and `custom_field:` were names in version 2 of paperless-ngx. They are only words now.

### Dates

| Example | Period |
| --- | --- |
| `2025`, `2025-03`, `2025-03-04`, also `2025/03/04`, `2025.03.04`, `202503` and `20250304` | the year, the month or the day |
| `"2025-03-04 15:30"`, `"2025-03-04T15:30:00Z"`, `20250304153000` | the minute or the second. `Z` is UTC |
| `today`, `yesterday`, `tomorrow` | the day |
| `this week`, `previous month`, `last quarter`, `this year` | the week, month, quarter or year of the calendar. A week begins on Monday |
| `december`, `dec`, `sept` | the month in this year |
| `"december 2025"`, `"2025 december 12"`, `"12 december 2025"`, `"december 12 2025"` | the month or the day |
| `"dec 24"`, `"24 dec"` | the day in this year |
| `"december 12, 2025"`, `december,2025`, `24,dec` | A comma is the same as a space. Without spaces, a date needs no quotes |
| `"last monday"`, `"next tuesday"` | the day. The quotes are needed |
| `now`, `-7d`, `"-1 week"`, `"+2 days"`, `now-1h`, `now+2d` | a moment |

- `[2024 to 2025]` begins with the first day of 2024 and ends with the last day of 2025. One end can be missing: `[2024 to]`. `{` and `}` mean the same as `[` and `]` here.
- In a range, a start without a year gets the year of the end, and an end without a year gets this year; if the start is later then, the one without a year moves, the start one year back or the end to the next year that fits. So `[october to march]` begins in October of the last year, and `[december to january 2024]` in December 2023. If both have a year, they change places.
- `[november to 2026]` is refused. A month or a day in front of a year alone needs a year too, as in `[2025-11 to 2026]`.
- Outside of a range, a value of several words needs quotes. Only `this week`, `previous month` and the others of this kind need none. In a range, no value needs them: `[-1 week to now]`, `[dec 24 to jan 5]`. An end can have single quotes, but no double ones.
- `created` is a date without a time, so a moment stands for its day. `added` and `modified` are moments, and `now` alone finds none of them.
- With a sign, `m` is a minute and `mo` a month: `-10m`, `-10mo`. After `now`, `m` is a minute and `M` a month: `now-1M`.
- The server reads the clock at each search, so a saved view with `created:today` shows other documents on the next day.
- The web interface has a menu for the common periods. It writes them into `query` behind a comma, as in `rent,created:"this month"`, and shows them again when a saved view has the same text. The days in the menu are the ones of the server, whatever the time zone of the browser is.

A wrong value has the status 400. The answer lists all wrong values of the query, and says for each what is right. The [differences](#differences-from-v363) name the spellings that only v3.6.3 knows.

### Typing errors

With `PAPERLESS_ADVANCED_FUZZY_SEARCH_THRESHOLD`, `query` also finds words with a small typing error. One letter can be missing, too much or wrong, or two neighbors can be swapped: `invoce`, `invoicee`, `invoise` and `invocie` find `invoice`. The rest of the word can go on, so `invoce` finds `invoices` too.

- This is for words and phrases in the title, the text, and the names of the correspondent, the document type and the tags. It is not for patterns, for Asian text, for other fields such as `notes`, and for anything after `NOT`. `NOT invoce` does not leave out the invoices.
- The documents that match the whole query without a typing error come first. All others have a lower score.
- `text` and `title_search` tolerate no errors.

The value of the setting is a number, and it also makes results shorter, in all three kinds of search. The best document has the value 1, and the server compares the score of each other one with it. It leaves out the documents below the setting, if the best one comes first or last in the list. With another order, such as the newest first, all documents stay. It never leaves out an exact document while one with a typing error stays. An operation on all documents of a list changes the ones that the list shows, if the client sends the [order of the list](documents.md#a-selection) with it.

The right value depends on the archive and on the query, so there is no good one for all. We asked for made-up documents with random words in an archive of 200, and got these numbers of documents:

| Query | Not set | 0 | 0.5 | 0.7 | 0.9 | 1 |
| --- | --- | --- | --- | --- | --- | --- |
| `payment`, in all documents | 200 | 200 | 200 | 200 | 27 | 1 |
| `lantern`, in 3 titles and 52 other texts | 55 | 55 | 11 | 3 | 3 | 3 |
| `payment service` | 194 | 194 | 194 | 58 | 23 | 1 |
| `lantren` | 0 | 55 | 55 | 55 | 55 | 3 |

So a high value hides documents that have the word. Use `0` if you only want to find words with typing errors. An installation that comes from paperless-ngx can keep its value. The numbers there are similar, but not the same.

A phrase with typing errors looks at the 1,024 most similar words, divided by the number of words in the phrase. Only words of documents that the user can see count.

### Differences from v3.6.3

We compared the answers for the queries in `comparison/data/corpus.yaml`, and for 11,000 random patterns with 2,500 words each in English, in German and in a language without word forms. These differences are left:

| Query | v3.6.3 | Depaper |
| --- | --- | --- |
| `*ation`, `organiz?tions` | A pattern is compared with the base forms of the words. `organization` has the base form `organiz`, so `*ation` does not find it. | It is also compared with the words as they are in the text. |
| `"fox quick"~3` | also finds `quick fox`. The other order counts like two more words between them. | The words must be in the order of the query. |
| `2024-17` | Both parts must be in the same field. | They can be in different fields. `"2024-17"` needs them together. |
| `fox\*` | finds nothing | The `\` has no meaning, so this is `fox` and any other word. |
| `created:2024,invoice` | is refused | The comma works like a space. A second number behind it is refused, as in `created:2024,2025`. |
| `title:201[2-9]` | is refused | This is a pattern like any other one. |
| `created:this week`, `last month`, `last week`, `last year` | is refused | This is a period. `last` is the same as `previous`. |
| `created:[2026 to now]`, `[this year to december]` in the year 2026 | A range from the current or a later year to a month, a day or `now` finds only its last day or month, or nothing. | It begins with the first day of the year. `[2025 to now]` is the same on both servers. |
| `created:[2024-05 to 2024]`, `[2024 to 2024-05]` | Beside a month or a day, a year alone is cut at a place that depends on the day of the search. | This is the whole year. |
| `created:[november to 2026]` | begins in 2025 or in 2026, depending on the day of the search | is refused, and the answer has the right spelling |
| `created:5pm`, `"dec 24 12:00"`, `"dec 24 2025 5pm"`, `[00:00 to 23:59]` | A time can stand alone, or behind a date with a name. | is refused. `"2025-12-24 17:00"` is right. |
| `created:202405011200`, `"2024-05-01 1200"` | is a minute | is refused. `"2024-05-01 12:00"` and `20240501120000` are right. |
| `created:"-1y2mo"` | is 14 months ago | is refused. `-14mo` is right. |
| `created:[2020 to 2025]` after a change of a document | can miss documents | finds all of them |
| `tag:[bills,unpaid]`, `title:[Invoice 1234]` | finds documents with both tags, or both words | is refused, because `[` begins a range. `title:(Invoice 1234)` is right. |
| `asn:18446744073709551615` | finds nothing | is refused, because no document can have this number |
| a word with a typing error | has no marked passage | The similar word is marked. |
| `"annual statment"` with the tolerance | finds the two words anywhere in the document | They must stand together, as in every phrase. |
| `ORD-2030` with the tolerance | One part is enough, so it finds all documents with `order`. | All parts must be there. |
| a threshold, and a list by `title`, `correspondent__name`, `document_type__name`, `owner`, `id` or an unknown name | leaves out weak documents | shows all, as with every order except the one by score |
| a threshold, and an operation on all documents of a list in another order | leaves out weak documents, although a list by date shows them | changes what the list shows, if the client sends its order |
| `税` | finds it only where it stands alone | also finds `所得税` |
| `dj's*` | finds `dj` | needs a word with `s` too |

## Similar documents

Choose the magnifying glass on a card or **Actions** and **Find similar documents** on an open document. The list shows the source title in place of the search box. Remove that filter to see the rest of the list again. A link to the list or a saved view keeps the source ID.

Use the **From** and **To** fields to narrow the results by date. A relative period such as **This month** would add a second search, so the dates menu offers only specific dates here.

For example, `GET /api/documents/?more_like_id=17&created__year=2025` finds documents from 2025 that resemble document 17. A version ID refers to the current document. The source itself never appears among the matches.

The index compares the title, the beginning of the text (up to 300,000 characters) and the names of readable tags, the correspondent and the document type. It considers up to 96 words from the text and 12 from each of the other fields. From these it picks up to 12 words that occur often in the source and rarely in other readable documents. Words in the same field of both documents carry more weight. The search runs locally.

A source without usable words or a current index entry gives an empty list. Results can differ from v3.6.3, especially in small archives. On all ten examples in the [comparison set](../comparison/data/corpus.yaml), at least five of the first ten matches also appear in the first ten of v3.6.3.

- Similarity always determines the order. Each `__search_hit__` reports a rank starting at 1 across all pages, a score of 0, empty highlights and null note highlights.
- Combining `more_like_id` with `text`, `title_search` or `query` gives 400, even when one is empty.
- A missing value, an invalid ID and a source the user cannot see give the same 403 response. The list returns plain text. JSON operations on a selection return an error object.

## Who sees what

The index has no permissions. For each search, the database says which documents the user can see at this moment. The search looks only at these. The score of a document also depends only on them, so it tells nothing about hidden ones.

The index has no names of labels, users and custom fields either, only their IDs. The search reads the names that the user can see. So a new name counts at once, also for 100,000 documents, and nobody finds a document by the name of a tag that is hidden from him.

- **Notes** need the permission to view notes. Without it, each part of a query with `notes`, `notes.user` or `num_notes` finds nothing, and no answer has a passage of a note.
- **The names of custom fields and the labels of choices** need the permission to view custom fields. The document itself shows only their IDs to the others. All other values are on the document, so everybody who sees it can find them.

One thing is left: the words of all documents are in the same lists. A search for a word in many hidden documents takes a little longer than one for a word that nobody uses. We measured less than half a millisecond for 100,000 documents. A search that needs almost 10 seconds can also be refused because of hidden documents.

## How the index follows the database

Each change of a document writes a stamp into `depaper_search_stamps`, in the same transaction. A stamp is a time in microseconds and only grows. Each entry of the index has the stamp of the state that it shows, and `modified_at` of the document. So an entry is right if both are the same as in the database, and every server can find out by itself what its index is missing.

The function `search::update_later` writes the stamp. Each function of `depaper-core` that changes something from the index must call it in its transaction, and `crates/core/tests/search_stamps.rs` checks that. If a function forgets it, the search still finds the change if there is a new `modified_at`.

One task of the server keeps the index in step:

- Every two seconds, and whenever a search needs it, it looks for new stamps and times. It reads these documents and writes their entries.
- At the start and every five minutes, it compares all documents. This finds what the stamps cannot show, for example an older copy of the database. For 100,000 documents, it takes a fraction of a second.

The files of the index keep the words of an entry that is gone until the server writes this part of the index again. It does so when a fifth of the entries of a part are gone. When a document or a version is [removed for good](trash.md#what-goes-and-what-stays), the comparison of all documents finds this out, and the server writes each part again that has old entries. So the words are gone from the disk after about five minutes. The file `cleaned` in the index says up to which removal this is done, so a stop of the server does not end the work.

A change never waits for the index and never fails because of it. The search waits: it looks for new stamps and times, and if there are any, it waits up to five seconds for the task. So a user finds his own change at once. If the time is over, or while many documents are missing, the answer has the documents that are there and a text in the field `search_warning`. A [selection](documents.md#a-selection) for an operation is refused then with the status 503, because nobody would see the warning.

Two servers can use one database, each with an index of its own. If they share the folder, one of them writes, and the others use its files. Their clocks may differ by a few minutes.

## A new index

The folder is `depaper-search` in `PAPERLESS_DATA_DIR`. The file `current` names the index that counts. The server builds a new one, and says why in its log, if

- there is none, or a file is damaged. The server compares all checksums at its start, and after a search met a problem;
- it belongs to another version of its form, to another search language, or to another archive.

The server works meanwhile. The search finds what the new index already has, with a warning. A stop loses at most the last ten seconds of the work, and the next start goes on.

If the server cannot write the index, for example because the disk is full, everything except the search works. The log has the reason once, and the server tries again after two seconds, later after a minute. If two servers share the folder, only the one that writes says so in its log. A new index that it could not finish leaves no files. Delete nothing by hand while the server runs, and use the command instead.

```sh
depaper document_index reindex               # build a new index beside the old one
depaper document_index reindex --if-needed   # do what the server does at its start
```

The names and the options are the ones of paperless-ngx. The server can run, and it answers with the old index until the new one is complete. The command and the server need the same language in their settings. If the command builds an index for another one, the searches of the server have a warning until it starts again with the same settings. `--heap-size-mb` limits the memory for new entries, 512 MB without it. `optimize` and `PAPERLESS_INDEX_TASK_CRON` have no effect, because the server does this work by itself.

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

These numbers are from before the index had the words as they are, which complete a word while somebody types. They make the index about a quarter larger, and a new one takes about a third longer.

We measured the tolerance for [typing errors](#typing-errors) without the database, with 100,000 made-up documents of 2,000 words from a list of 300,000, on 6 cores with ARM:

| Query | Exact | With the tolerance |
| --- | --- | --- |
| one or two words | 1 to 22 ms | 10 to 59 ms |
| a word of two letters | 1 ms | 0.4 s |
| a phrase of two common words | 37 ms | 0.6 s |
| 452 words with `OR` | 0.1 s | 7.7 s |
| 679 words of two letters with `OR` | 48 ms | refused after 10 s |

None of these searches needed more than 200 MB of memory.

A new name of a tag needs no new entries. If somebody deletes a tag that 100,000 documents have, all of them get new entries. This takes about a minute, and searches have a warning meanwhile.

The program needs up to 1.23 GB of memory while it builds the index of this archive. This number includes files of the index that the operating system can take out of the memory at any time. After the build, 0.55 GB stays until the next start, because the C library does not give back all unused memory. After several complete rounds in one process, 1 GB stayed, and it did not grow further. With `MALLOC_ARENA_MAX=2`, less than 0.4 GB stayed. After a start with a complete index, the server needs 12 MB.

## Search from any page

Press `/` to focus the search at the top of the interface. Type at least three
characters to find documents and other archive objects. Arrow Up and Arrow
Down move between results. Arrow Left and Arrow Right move between actions on
one result. Enter opens a single match or opens the document list. Ctrl or Cmd
opens a result in another tab. Press Escape to clear the search and again to
return to the page.

Each group shows up to three matches that the signed-in user can see. The
search settings can limit document matches to titles and can choose the type
of search used by the document list. A result can only be edited by a user
with the right to make that change.

In the document list, choose **Full text** and type the start of a word, at
least two characters. Arrow Down and Enter pick a suggestion. The next Enter
runs the updated query. Suggestions are ordered by the number of visible documents that
contain the word. The title, content and visible tags, correspondents and
document types can contribute a word.

Clients can call `GET /api/search/?query=...` and add `db_only=true` to search
only titles for document results. `GET /api/search/autocomplete/?term=...`
requires permission to view documents. Its optional `limit` defaults to 10
and is capped at 1,000. The term is the start of one word: with a space or a
sign inside, the answer has no words. The index checks a three-second time
limit and returns no suggestions if it reaches that limit. Waiting for a
turn and looking up visible documents happen before the timer starts.

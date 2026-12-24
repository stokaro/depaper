# Search engine, query language and equal ranking

Issue: [#47](https://github.com/stokaro/depaper/issues/47). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

## Decision

- Depaper uses the library [Tantivy](https://github.com/quickwit-oss/tantivy), now version 0.27, inside its own process. The index is a folder beside the database. [search.md](../search.md) explains how Depaper uses it.
- Depaper has its own parser for the query language. It is written from the issues and from the public documentation of Whoosh.
- Two servers give an equal result when they find the same documents. The order must mostly agree, and the scores do not count.

## Engine

| Option | Result | Reason |
| --- | --- | --- |
| Tantivy | chosen | The documentation of paperless-ngx names it as the engine since version 3. So the rules for words, similar spellings and relevance behave alike with little work, on all three database systems. |
| Search of the database | rejected | SQLite, PostgreSQL and MariaDB differ in word forms, ranking and tolerance for mistakes. The result would depend on the database. Parts of words, and text in Chinese, Japanese and Korean, need extra work for each system. |
| Own index | rejected | It costs much and gives the user nothing. |

**License.** Tantivy is under the MIT License. With `frostem`, it brings 57 packages into `Cargo.lock` that Depaper did not have before. All of them have licenses from the list in `deny.toml`. Using a library with a free license copies nothing from paperless-ngx. The fields of the index and all code around it come from the issues and from the documentation of Tantivy.

**Size.** The library makes the program 4.8 MB larger, and a compressed image about 2 MB. We measured it with a small program that writes an index and uses each kind of query that Depaper needs: words, phrases, patterns, similar spellings, similar documents and marked matches. It was a release build without symbols on macOS with an ARM processor. There is no image yet, so #23 can give the final number.

**Features.** Only `mmap`. Depaper has its own rules for words, so that a query and the marked passage always agree, and gets the forms of words from the library `frostem`. The index does not store the texts, so it needs no compression. We leave out `columnar-zstd-compression`, because its code is in C.

**Consequences:**

- The index and the database can disagree after a crash. [#50](https://github.com/stokaro/depaper/issues/50) describes how the server finds and repairs that. The database is always right, and the index can be built again from it.
- The index of paperless-ngx is never read. An installation that is taken over gets a new one ([#19](https://github.com/stokaro/depaper/issues/19)).
- Only one process can write to an index. Depaper has one server process, see [server-architecture.md](server-architecture.md).

## Sources for the query language

Users write queries in the language of Whoosh, an older search library, and saved views hold such queries. [#133](https://github.com/stokaro/depaper/issues/133), [#134](https://github.com/stokaro/depaper/issues/134) and [#135](https://github.com/stokaro/depaper/issues/135) describe the parts that users see.

An implementer may use, in this order:

1. the issues, the documentation of paperless-ngx, and the behavior of a running instance
2. the [documentation of Whoosh](https://whoosh.readthedocs.io/en/latest/querylang.html)
3. the source code of Whoosh itself, only for a case that the first two do not settle. It is an independent project under the BSD-2-Clause License. Name the file in the pull request. If you take over code, the pull request must also add the license text, and `BSD-2-Clause` needs an entry in `deny.toml`.

Another implementation of the language needs a decision first: who wrote it, and is it independent of paperless-ngx?

The source code of paperless-ngx is closed to implementers here too, also its code that adapts Whoosh or Tantivy.

## Equal results

The comparison suite sends the same queries to both servers. [comparison.md](../comparison.md#search) explains how to run it.

| Rule | Limit |
| --- | --- |
| The same documents are found, also with a tolerance for typing errors. | every query |
| A date finds the documents with this date. The stored dates decide and not the reference, because it misses some documents (#134). | every query |
| The order by a field is the same. Documents with an equal value can change places. | every query |
| Clear cases are right: a match in the title before a match in the text, more of the words before fewer, a rare word before a common one, a short text before a long one. | every query |
| At least 8 of the first 10 documents are the same. | 95 of 100 queries |
| The first document is the same. | 90 of 100 queries |
| At least 5 of the first 10 similar documents are the same. | every query |

Documents with an equal score are one group. Their order has no meaning, so a different order inside a group is not a difference. This also counts when the group begins inside the first ten documents and ends outside of them.

The scores themselves are not compared. The same installation of paperless-ngx gives other scores after it has built its index again, so even two of them do not agree. The number `score` in the API is only for comparing the documents of one answer.

The queries and the 623 synthetic documents are in `comparison/data/corpus.yaml`. An exception from a rule needs an entry with a reason in `comparison/differences.yaml`. The limits were proposals of the issue. The first comparison with the search of Depaper, in [#49](https://github.com/stokaro/depaper/issues/49), kept them: the first ten documents were the same for 101 of 101 queries, and the first document for 100 of 101. A change of a limit is a change of this record.

# Time document lists, search and thumbnails

This measures the first page with three kinds of access, a filtered list,
a full text search, autocomplete and a page of thumbnails. It is part of
the [speed and memory checks](https://github.com/stokaro/depaper/issues/181).
Import, initial indexing, OCR and drawing the page in a browser are outside
the timed requests.

## Repeat the comparison

Use a Docker context with room for two copies of the sample, a database
and the images. The 100,000-document sample alone takes about 2 GiB and
can take a long time to import. From the repository root, set `context`
to your test context and `image` to a [local Depaper build](image.md)
on that engine. The client image is `node:24-trixie-slim`. The reference
also needs `redis:8-alpine`.

```sh
for count in 1000 20000 100000; do
    bash comparison/speed/run.sh "$context" reference "$count" || break
    bash comparison/speed/run.sh "$context" "$image" "$count" || break
done
```

The first command for each size builds the [invented archive](../crates/test-documents/README.md)
under `target/sample-<count>`. The second one uses exactly those files.
Only use directories made by the sample generator. Use a fresh path for
a different version of the generator or after an interrupted generation.
The optional fourth argument selects a sample directory. To use a sample
from a generator container instead, pass `-` and pipe in the output of
`docker --context "$context" cp "generator:/tmp/s$count" -`.

Each invocation imports into empty volumes, creates a temporary administrator
and sets passwords for the two sample accounts. The containers use a private
network with no published ports. The client connects only to the loopback
address in the server container. The script removes the containers, volumes
and network on exit. The generated sample stays on disk.

## What the times mean

On December 29 and 30, 2026 we ran both servers on the same shared Linux arm64
Docker engine with 18 logical CPUs and about 23.5 GiB of RAM. Each server
had two CPUs, a 4 GiB memory limit, SQLite and one task worker. Scheduled
mail collection, training and trash cleanup were off. The reference ran
with a separate Redis broker and scheduled indexing turned off. We tested
paperless-ngx v3.6.3 first at each size, then the Depaper image built from
`ea9df5ae0`. These are warm requests after startup. Background work and
other users of the machine can affect the times.

The client requests `GET /api/documents/?ordering=id&page_size=25` with
API version 10 and a token. It checks the count, page length and each ID,
title suffix and final line of text, including the three warm-up requests.
It then times 21 requests in sequence, from the start of the request until
the last byte arrives. Parsing and checks are outside that interval. The
median is the eleventh sorted time and the 95th percentile is the twentieth.

The administrator sees all documents. The owner has access to every one
through ownership. The reader can open only ten, evenly spaced through
the archive. The target compares medians. At 100,000 documents the reader
must also get the page in less than one second.

| Documents | Account | Reference median (ms) | Reference p95 (ms) | Depaper median (ms) | Depaper p95 (ms) | Target |
| ---: | --- | ---: | ---: | ---: | ---: | --- |
| 1,000 | admin | 35.85 | 43.00 | 5.83 | 8.08 | Reached |
| 1,000 | owner | 39.29 | 48.65 | 6.92 | 9.95 | Reached |
| 1,000 | reader | 35.76 | 73.36 | 4.92 | 6.14 | Reached |
| 20,000 | admin | 46.50 | 74.12 | 2.83 | 4.72 | Reached |
| 20,000 | owner | 96.88 | 131.48 | 4.17 | 6.55 | Reached |
| 20,000 | reader | 51.23 | 66.43 | 11.17 | 13.49 | Reached |
| 100,000 | admin | 62.02 | 79.79 | 8.09 | 73.38 | Reached |
| 100,000 | owner | 162.71 | 180.65 | 19.22 | 80.79 | Reached |
| 100,000 | reader | 81.39 | 91.45 | 96.68 | 173.01 | Missed |

At 100,000 documents the reader could see only ten rows. That request
finished within a second but missed the reference median by 15.29 ms.
The administrator and owner were faster than the reference for this size.

After the changes to large documents in `55efe776c`, we repeated the
Depaper run on the same machine. The 1,000-document medians in the order
above were 4.95, 4.66 and 3.67 ms. At 20,000 they were 3.26, 4.67 and
12.53 ms. The engine stopped during the larger import. The table keeps
all nine results from the first revision. The effect of the change at
100,000 documents is still unknown.

## Filters, search and thumbnails

The same command times four more requests as the administrator. The client
uses the same warm-up, sample size and timing rules as for the first page.
It checks every response before accepting the time.

- **Five filters.** Select the owner with ID 1, any of tags 1 through 3,
  dates on or after February 1, 2024, serial numbers above 100 and original
  file names that contain `6`. The client works out the expected IDs from
  the numbering and date cycles in the generator. The three sizes have
  44, 1,507 and 9,437 matches. The first 25 must be in ID order.
- **Full text.** The phrase `"Reference 0000427"` must find exactly one
  letter, with ID 427. The client checks its title and text.
- **Autocomplete.** The prefix `referen` must suggest `Reference`,
  ignoring case, in a list of at most ten words.
- **Thumbnails.** Request the first 25 WebP files with up to six requests
  in flight. One sample covers the whole page, from the first request to
  the last byte. The client checks the SHA-256 digest of the 25 original
  thumbnails in ID order. A placeholder or a picture of another letter
  fails the check. To verify the digest after changing the generator, run
  `cat target/sample-1000/thumbnails/00000{01..25}.webp | sha256sum` in Bash.

## Regular check

Each image job in CI runs the 1,000-document case against Depaper. A
median of 180 ms or more for any account fails the check. This leaves
room for slower runners. A test adds a 200 ms delay to a local HTTP
endpoint and checks that the same rule catches it. The large samples
run separately by hand. The script also fails if the restricted reader
takes a second or more at 100,000 documents.

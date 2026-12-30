# Measure archive startup, memory, lists and search

This measures the first page with three kinds of access, a filtered list,
a full text search, autocomplete and a page of thumbnails. It is part of
the [speed and memory checks](https://github.com/stokaro/depaper/issues/181).
The [startup trial](#first-request-and-idle-memory) also measures a restore.
The [bulk trial](#change-a-tag-on-1000-documents) changes 1,000 letters.
The [index trial](#rebuild-the-search-index) times a complete rebuild.
The [PDF trial](#import-a-text-pdf-and-a-scan) checks a text upload and
ten scanned pages. These four longer trials run separately from CI.
Only the scan includes OCR in its processing time. None of the timers
include drawing the page in a browser.

## Repeat the comparison

Use a Docker context with room for two copies of the sample, a database
and the images. The 100,000-document sample alone takes about 2 GiB and
can take a long time to import. From the repository root, set `context`
to your test context and `image` to a [local Depaper build](image.md)
on that engine. The client image is `node:24-trixie-slim`. The reference
also needs `redis:8-alpine`.

To get one Markdown table for all targets, use Node.js 24 as in the
client image and run this from the repository root.

```sh
node comparison/speed/compare.mjs "$context" "$image"
```

The command runs each trial on v3.6.3 first. It uses the same sample
for Depaper and a fresh installation for each trial. The list trial
also times the bulk change. Startup, index rebuild and PDF import each
have their own trial. This takes hours for the full set. Append
`0`, `1000`, `20000` or `100000` to run a single size. Zero measures
startup and idle memory only. At 100,000 the default for restore
memory is polling. Set `DEPAPER_RESTORE_SAMPLING` to choose another
method as described [below](#restore-an-export).

The table compares the displayed numbers. The target for idle memory
is at most one quarter of the reference. For other rows the target is
at most the reference value. A missed target appears in the table.
A failed trial or an incomplete pair stops the command before it
prints that size. The individual commands below include the underlying
samples and percentiles.

To run just the list, filter, search and thumbnail trials, use this loop.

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

## Repeat on x86_64

On December 30, 2026 we ran all seven requests on one shared Linux
x86_64 host with 16 logical CPUs and about 58.6 GiB of RAM. Both servers
used the limits, settings, accounts and client above. We measured the
reference first at each size. The two Depaper builds used the Rust
release profile on Debian 13 with glibc. The test image included the
server and Ptah, without a separate web build. OCR was off. We set the
same memory variables as in the [regular image](image.md). These builds
used the allocator of glibc, which ignores the mimalloc settings.
Both builds used the same SQLite database, media files and search index
at each size. We stopped the first server
before starting the second. The browser and the time to import the
sample were outside these measurements.

The first build is `bd7fc8631` and the second is `55a6b674a`. The table
compares the new median with the reference. All times are in milliseconds.
These results do not replace the earlier arm64 measurements.

| Documents | Request | Reference median | p95 | First median | p95 | New median | p95 | Target |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 1,000 | admin | 36.03 | 47.96 | 3.42 | 4.30 | 3.10 | 4.03 | Reached |
| 1,000 | owner | 40.41 | 50.28 | 3.70 | 5.20 | 3.58 | 4.18 | Reached |
| 1,000 | reader | 31.68 | 48.69 | 3.32 | 4.33 | 3.11 | 4.31 | Reached |
| 1,000 | Five filters | 34.21 | 44.72 | 3.49 | 4.74 | 3.45 | 3.72 | Reached |
| 1,000 | Full text | 24.13 | 31.98 | 3.20 | 3.87 | 2.96 | 3.72 | Reached |
| 1,000 | Autocomplete | 5.50 | 6.01 | 3.35 | 3.56 | 1.89 | 2.31 | Reached |
| 1,000 | Thumbnails | 365.75 | 424.62 | 12.72 | 30.89 | 8.79 | 18.36 | Reached |
| 20,000 | admin | 47.73 | 63.36 | 5.32 | 6.74 | 5.53 | 7.17 | Reached |
| 20,000 | owner | 69.20 | 88.55 | 8.34 | 15.69 | 8.54 | 9.77 | Reached |
| 20,000 | reader | 55.69 | 72.88 | 17.77 | 26.54 | 12.24 | 15.79 | Reached |
| 20,000 | Five filters | 60.67 | 77.59 | 19.42 | 25.10 | 19.68 | 24.42 | Reached |
| 20,000 | Full text | 25.81 | 32.01 | 28.35 | 35.69 | 22.49 | 27.12 | Reached |
| 20,000 | Autocomplete | 5.78 | 6.38 | 38.55 | 46.52 | 20.65 | 28.10 | Missed |
| 20,000 | Thumbnails | 315.41 | 348.31 | 101.47 | 116.44 | 96.63 | 158.59 | Reached |
| 100,000 | admin | 95.32 | 112.49 | 9.42 | 70.29 | 8.45 | 12.85 | Reached |
| 100,000 | owner | 217.63 | 252.69 | 88.23 | 92.97 | 19.78 | 36.05 | Reached |
| 100,000 | reader | 141.51 | 156.52 | 206.03 | 299.48 | 43.36 | 53.58 | Reached |
| 100,000 | Five filters | 249.83 | 285.46 | 65.16 | 104.57 | 81.44 | 93.37 | Reached |
| 100,000 | Full text | 24.58 | 39.50 | 48.88 | 77.03 | 106.73 | 128.89 | Missed |
| 100,000 | Autocomplete | 5.50 | 6.06 | 95.32 | 123.98 | 89.14 | 103.57 | Missed |
| 100,000 | Thumbnails | 357.52 | 473.85 | 506.54 | 634.01 | 500.18 | 588.22 | Missed |

The new build met 17 of the 21 targets. The reader with ten grants
opened the 100,000-document list in 43.36 ms at the median and 53.58 ms
at the 95th percentile. It met both the reference time and the separate
one-second limit. Autocomplete missed the target at both larger sizes.
Full text and the thumbnail page also missed at 100,000.

The 100,000-letter full text median rose from 48.88 to 106.73 ms.
In a separate run the first build took 136.15 ms and the intermediate
build `8845e550d` took 96.76 ms. The times vary on this shared host.
The [test with controlled edit times](#why-the-first-few-minutes-cost-more)
below examines one factor. The main table keeps the measured slowdown.

### When the reader has many grants

The regular sample gives the reader ten grants. A second check gave the
same reader a direct view grant on every document, with ownership unchanged.
For this check only we stopped both servers, verified the original ten
grants in the disposable SQLite database, added the missing ones and
checked the new count. The client then required the same count and IDs
as for the owner. We timed both Depaper builds again with the same warm-up
and 21 requests. There is no reference target for this extra check.

| Documents | First median (ms) | First p95 (ms) | New median (ms) | New p95 (ms) |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 4.97 | 5.97 | 4.73 | 5.04 |
| 20,000 | 16.16 | 20.86 | 20.50 | 28.23 |
| 100,000 | 90.31 | 122.73 | 87.65 | 115.78 |

Looking up a set of grants once per query helps the reader with ten
grants. A reader with a grant on every letter can pay more for building
that set. At 20,000 letters the median rose from 16.16 to 20.50 ms.
The server still checks permissions against the database for every
request. A lookup of a single document keeps its original access check.


### Why the first few minutes cost more

A restore can replace fields on existing documents. It marks every
document for an index update. For five minutes after a change, a search
also checks the recent rows against the index. This covers transactions
that finish late and differences between server clocks. With a fresh
restore the recent rows can include every document in the archive.

We isolated this cost in a separate SQLite test on the same host. We
copied the first invented letter into 20,000 test rows with distinct
numbers and kept one possible completion for `referen`. We set the index
stamps on all rows, restarted the same release build, waited for the
completion and timed 15 local HTTP requests. We alternated between
stamps six minutes old and fresh stamps. The two medians were 0.92 and
0.67 ms with the older stamps and 15.45 and 14.57 ms with fresh ones.
This test isolates the effect of recent changes. The main table keeps
the times measured after the actual restore.

An absent word still needs the full check in this build. The same test
with `missingword` took 17.17 to 18.21 ms with the older stamps and
31.06 to 33.04 ms with fresh stamps. For a restricted reader, even
one possible completion must go through the full check so the time
does not reveal a word in another person's document.

We repeated the comparison with 100,000 synthetic rows to separate
the cost of checking changes from the cost of the query. These rows
repeat the first sample text with different reference numbers. They
have no tags or other files. We waited for the server to report
`tasks.index_status` as `OK` after each restart. We also checked that
the log recorded a complete index before each set of measurements.
The first attempt without this check returned the right letter while
the server was still indexing. We excluded that attempt.

Both builds used the same two CPU and 4 GiB limits. We alternated
between stamps six minutes old and fresh stamps twice per build. Each
number is the median of 21 requests after three warm-ups, in milliseconds.
These times include parsing and checking the answer. Full text had
to return only letter 427 and autocomplete only the word `Reference`.

| Request | Stamps | First build, run 1 | Run 2 | New build, run 1 | Run 2 |
| --- | --- | ---: | ---: | ---: | ---: |
| Full text | Six minutes old | 53.38 | 55.41 | 20.08 | 17.53 |
| Full text | Fresh | 156.98 | 166.86 | 118.72 | 99.85 |
| Autocomplete | Six minutes old | 101.62 | 138.04 | 1.09 | 1.13 |
| Autocomplete | Fresh | 243.11 | 226.42 | 86.80 | 78.74 |

In this test the new build took less time with both ages of stamps.
The time since a restore can make a large difference even with a
complete index. This does not establish why the first build was faster
for full text in the main 100,000-letter trial.

### Read recent changes in one query

We repeated the 100,000-row test above on a shared Linux arm64 machine.
Each server had two CPUs and 4 GiB of memory. Both used the same SQLite
database and release profile on Debian 13. The first build is
`4068e8512`. The second is `df3339a16`. These measurements compare
Depaper with itself. They use a different machine from the reference
timings above.

We set the change stamps with the server stopped. All rows had older
edit times. We checked the index log, the status, the count and each
answer as above. We ran the old build, the new one twice and the old
one again, first with fresh stamps, then with stamps six minutes old.
The table shows median times in milliseconds for 21 requests per run
after three warm-ups. It includes decoding and checking the HTTP reply.

| Request | Stamps | Old, run 1 | Run 2 | New, run 1 | Run 2 |
| --- | --- | ---: | ---: | ---: | ---: |
| Full text | Six minutes old | 11.67 | 9.98 | 8.71 | 8.86 |
| Full text | Fresh | 140.05 | 115.38 | 39.15 | 38.77 |
| Autocomplete | Six minutes old | 1.18 | 0.95 | 1.05 | 0.79 |
| Autocomplete | Fresh | 107.17 | 95.28 | 30.65 | 29.08 |

With fresh stamps the new build took about a third of the time for
both requests. With older stamps the gap was smaller and the two pairs
of completion times overlapped.

The query now returns each document once, even if it has both
a recent stamp and a recent edit. SQLite can send the results to the
server in one value. If there are more than 131,072 changes, the server
discards the partial result and runs the full query again. Neither
the five-minute window nor the permission checks have changed.

### Looking up the tags of one file

After the x86_64 comparison we changed the check for hidden names on
each file. SQLite used to scan all document and tag pairs for one
thumbnail. The new query checks the pairs for that document by ID.
A hidden tag still keeps the file name private.

We checked this separately on the same host on December 30, 2026.
We compared `857dc794e` with `07c151cbc` using the development
profile with debug information off. The build container had six CPUs
and 14 GiB. We started each server on a
fresh SQLite database with 100,000 numbered copies of the first letter.
We tried one of ten tags per letter and then three tags selected from
100 with the same rule as the archive generator. Only the first 25
thumbnails were needed.
We copied them from the sample, waited for indexing and compared every
response with the corresponding file.

A Python client on loopback made up to six requests at a time as the
administrator, with a new connection per file. After three warm-up pages
we timed 21 pages of 25 thumbnails each. We reversed the order of the
builds for the second run.

| Tags | Run | Before median (ms) | Before p95 (ms) | After median (ms) | After p95 (ms) |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1 | Original build first | 134.05 | 169.79 | 19.00 | 40.59 |
| 1 | Revised build first | 119.19 | 190.99 | 23.81 | 60.24 |
| 3 | Original build first | 571.63 | 609.58 | 20.81 | 44.48 |
| 3 | Revised build first | 496.17 | 583.26 | 20.56 | 47.58 |

The smaller fixture and the different build, client and limits make
this a check of the change alone. The table for the full import still
shows the missed target for thumbnails.

## Change a tag on 1,000 documents

Pass `--bulk` to include a write test. If you also specify a sample path,
put it before `--bulk`. Both commands
work on disposable copies. They create three tags and leave the sample on
disk unchanged. Run the reference first.

```sh
for count in 1000 20000 100000; do
    sample="target/sample-$count"
    bash comparison/speed/run.sh "$context" reference "$count" "$sample" --bulk || break
    bash comparison/speed/run.sh "$context" "$image" "$count" "$sample" --bulk || break
done
```

The client finishes all read timings first. As the administrator it checks
the first 1,000 letters in ID order, creates a tag and checks that no letter
has it. Timing starts at the bulk request and ends at the first successful
task result. The client waits 100 ms between polls, so a short change can
finish well before the client sees it. The numbers include time in the
queue and the requests for progress. They exclude tag creation, verification
and any background indexing after the task finishes.

The client reads back all documents with that tag in pages of 100. It
requires exactly the original 1,000 IDs, titles ending in the right numbers,
matching references in the text and exactly the old tags plus the new one
on each letter. A failed task or wrong
answer stops the run. The client repeats the change with a different
tag each time. The table shows all three times and their median in milliseconds.

| Documents | Reference 1 | 2 | 3 | Median | Depaper 1 | 2 | 3 | Median | Target |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 1,000 | 19426.48 | 14678.67 | 22136.02 | 19426.48 | 116.06 | 125.77 | 222.55 | 125.77 | Reached |
| 20,000 | 15627.19 | 12926.23 | 21048.40 | 15627.19 | 132.51 | 121.83 | 123.39 | 123.39 | Reached |
| 100,000 | 12104.54 | 9990.37 | 14067.41 | 12104.54 | 280.12 | 152.30 | 138.97 | 152.30 | Reached |

## First request and idle memory

Use `--startup` to time two starts of a server. Pass zero for an empty
installation. The other sizes use a completed import.

```sh
for count in 0 1000 20000 100000; do
    if [ "$count" = 100000 ]; then
        export DEPAPER_RESTORE_SAMPLING=poll
    else
        unset DEPAPER_RESTORE_SAMPLING
    fi
    bash comparison/speed/run.sh "$context" reference "$count" --startup || break
    bash comparison/speed/run.sh "$context" "$image" "$count" --startup || break
done
```

The client starts first. The clock starts at the Docker engine's
`StartedAt` time for the server container. The client polls the root
page over loopback at 25 ms intervals, signs in as the trial administrator
and reads the first page of documents. It records the end time on the same
host after checking the count, page length and sample letters. Time includes
initial setup, sign-in, parsing and verification. It excludes preparing the
sample, importing it, starting Redis and creating the containers. A temporary
gateway or service error can delay the first request. A wrong answer fails
the measurement.

The client then stops making requests. After 30 seconds the driver takes
three consecutive `docker stats --no-stream` readings. The table shows
the median memory use of the server container in MiB. This includes
its workers. It excludes the client and the separate Redis container.
After a clean stop we start a new container with the same volumes. For
the empty archive this second start uses an initialized database. No
operating system caches are cleared.

We used the x86_64 host and settings above on December 30, 2026. We ran
v3.6.3 first at every size and used Depaper `55a6b674a`. Each row shows
one start per server from the accepted trials below. During the first
start the server can still be building its index
when we sample memory. Idle here means the client has stopped sending
requests. The time target is at most the reference time.
The memory target is at most a quarter of the reference memory use.

| Documents | Start | Reference (ms) | Depaper (ms) | Time target | Reference (MiB) | Depaper (MiB) | Memory target |
| ---: | --- | ---: | ---: | --- | ---: | ---: | --- |
| 0 | first | 38532 | 1631 | Reached | 588.30 | 60.15 | Reached |
| 0 | restart | 20682 | 424 | Reached | 576.80 | 13.59 | Reached |
| 1,000 | first | 39737 | 698 | Reached | 579.70 | 38.55 | Reached |
| 1,000 | restart | 38925 | 604 | Reached | 575.60 | 17.02 | Reached |
| 20,000 | first | 29486 | 671 | Reached | 581.00 | 157.20 | Missed |
| 20,000 | restart | 23736 | 691 | Reached | 576.80 | 68.38 | Reached |
| 100,000 | first | 26264 | 771 | Reached | 588.50 | 383.60 | Missed |
| 100,000 | restart | 19545 | 523 | Reached | 582.50 | 79.80 | Reached |

Depaper reached the time target for all eight starts. At 20,000 and
100,000 documents it missed the memory target on the first start and
reached it on restart. The two samples cannot isolate the cost of indexing.

### Memory after indexing on Linux with glibc

A native Linux build with glibc can keep memory after its first large
index build. For a server with little free memory, try the optional
allocator when building the program from source.

```sh
cargo build --locked --release -p depaper --features mimalloc
MIMALLOC_PURGE_DELAY=0 MIMALLOC_ALLOW_THP=0 target/release/depaper serve
```

The switch selects mimalloc for the server process.
The default build with glibc still uses its system allocator. The
[container image](image.md) already uses mimalloc 2 with musl and
additional C compiler settings. It needs no change.

On December 30, 2026 we tested release builds on Debian 13, Linux
arm64, with two CPUs and 4 GiB. We set both variables above for
both builds. The default build was `767beec37`. The second was
`25afdf41b` with the feature enabled. Each run started with a fresh copy
of the same SQLite database and media for 100,000 invented letters,
without a search index. OCR was off. We signed in and requested the first
page of 25 documents. We then stopped making requests for 50 seconds. We
checked index completion in the log, the index status in the API,
one exact search hit and the expected autocomplete result.

The memory column is the server process's anonymous resident memory
(`RssAnon` in Linux) after that wait. It excludes file-backed pages.
The quarter-memory target above uses Docker readings for the whole
container. These measurements cannot establish that target. The index
column shows the first sample with a completed index, measured from
process start. The last two columns give median request times over
21 requests each, after three warmups.

| Allocator | Index complete by (s) | Anonymous memory (MiB) | Full text (ms) | Autocomplete (ms) |
| --- | ---: | ---: | ---: | ---: |
| glibc | 6.632 | 381.72 | 6.59 | 0.56 |
| mimalloc | 8.818 | 53.59 | 14.44 | 2.08 |
| mimalloc | 8.558 | 41.38 | 9.65 | 1.14 |
| glibc | 8.506 | 378.95 | 8.49 | 1.17 |

The table shows the order of the runs on a shared host. All four
used the same four index threads and 128 MiB writer budget.
Changing only the allocator reduced the memory left after indexing
by at least 85% in these runs. This points to memory retained by
the allocator. The measurements do not identify individual allocations.
Full text requests were slower in both runs with mimalloc. Index
completion and autocomplete times also varied. Check both memory and
response times on your own workload before choosing this build.

## Restore an export

We also timed a full restore. This uses the documented
`document_importer` command with the invented export in a private
container. Timing starts and ends at the Docker engine's start and finish
times for that container. It includes setup inside the container and
the importer's own work. It excludes copying the sample to the host
and starting the server. These times are for restoring an entire
archive. They do not measure importing one PDF or recognizing a scan.

By default the driver streams `docker stats` for the importer. It records the
highest memory reading in MiB and the number of readings, including
repeated values. The client can miss short spikes and initial work
before the first reading. The report excludes the separate broker and
the client. An inactive container can have a placeholder at the start
or end. A gap between readings or an unexpected limit fails the check.
The importer must exit successfully and the first page must pass on both
starts before the driver reports the restore. For both columns, the
goal is a result no higher than the reference.

At 20,000 documents the first streams had four gaps for the reference
and two for Depaper. We repeated both. At 100,000 the reference stream
had one gap and the repeat had none. Depaper had 18 gaps and then 11.
We repeated both servers with `DEPAPER_RESTORE_SAMPLING=poll`. This asks
for one reading at a time with `docker stats --no-stream`, starting the
next request as soon as the last one finishes. We used that pair for
both starts and the restore at 100,000. Polling samples less often, so
the peak estimate is less precise. The same gap and limit checks apply.

| Documents | Reference (ms) | Depaper (ms) | Time target | Reference (MiB) | Readings | Depaper (MiB) | Readings | Memory target |
| ---: | ---: | ---: | --- | ---: | ---: | ---: | ---: | --- |
| 1,000 | 50890 | 37172 | Reached | 743.30 | 102 | 74.83 | 74 | Reached |
| 20,000 | 131273 | 914184 | Missed | 994.60 | 262 | 98.73 | 1828 | Reached |
| 100,000 | 368408 | 2144607 | Missed | 2061.31 | 182 | 568.30 | 1058 | Reached |

At 100,000 documents the restore took 35 minutes 45 seconds in Depaper
and 6 minutes 8 seconds in the reference. Depaper missed the time target
at both larger sizes and reached the memory target at all three sizes.
These results predate the change to [file lookups during a restore](https://github.com/stokaro/depaper/pull/1070).
Each row is a single comparison on a shared host. Repeat the same size
on the same host to measure a change.

### Restoring independent files in parallel

For [#1077](https://github.com/stokaro/depaper/issues/1077) we repeated the
100,000 letter run on the same host with the same sample, two CPUs,
4 GiB of memory, OCR off and polling. Each release build starts at
`55a6b674a`. The second adds the four restore files from `e0e01c3ff`
(#1070). The third has the same four files from `4d3d9b946`, including
the change to file preparation. The driver is from `dd680d3d7`.
Each start checked the document count and the first page.

| Depaper build | Restore (ms) | Highest reading (MiB) | Readings | First start (ms) | Restart (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original run above | 2144607 | 568.30 | 1058 | 771 | 523 |
| Fewer file name lookups | 1938426 | 478.60 | 943 | 822 | 465 |
| Also prepare files in parallel | 936383 | 592.30 | 463 | 594 | 457 |

The last restore took 15 minutes 36 seconds, 56% less time than the
first. It still took 2.54 times as long as the reference. These are
individual runs on a shared host. All three had no gaps in the readings.

Up to 16 workers copy and sync private files at a time. Each batch
still records its journal before publishing files in order. Each file
still gets a separate directory sync. If any target in a batch has a
subdirectory, preparation stays serial. This avoids removing an empty
directory while another worker opens a file there. These letters use
flat names.

### Syncing directory entries after each restore batch

On December 30, 2026 we tested [#1082](https://github.com/stokaro/depaper/issues/1082)
on a shared Linux arm64 host. A release build of `3860f161c` ran before
and after two runs of the same build with grouped directory syncs and
the recovery checksum check from [#1084](https://github.com/stokaro/depaper/issues/1084).
These runs predate the change to startup after an interruption.

Each run used a new SQLite installation in the same Docker volume,
two CPUs, 4 GiB, OCR off and the same export of 100,000 letters. The
timer covered the whole `document_importer` process. After each run
we checked SQLite, the document and file counts, the original checksums
and the empty recovery journal. All 100,000 originals and 100,000
thumbnails matched the export byte for byte.

| Run order | Separate syncs (ms) | Grouped syncs (ms) | Time saved |
| --- | ---: | ---: | ---: |
| Separate first | 554248 | 233215 | 58% |
| Grouped first | 566854 | 220951 | 61% |

The importer still syncs each file before recording the batch. It
then gives the files their names in order and syncs each directory
handle before continuing. This changes the order of the calls and
keeps their count. Other builds ran on the same host. Compare within
each pair, separately from the x86_64 runs above.

We also repeated the [startup test](#first-request-and-idle-memory)
on this host, including the restore. We ran v3.6.3 first, then
Depaper `66681e568`, which also handles interrupted startup. We used
the driver from `dd680d3d7`, the same sample and limits, and polling
for both servers. The Depaper test image used the Debian 13 release
build with Ptah and the regular allocator settings, without the web
build. OCR was off.

| Server | Restore (ms) | Highest reading (MiB) | Readings | First start (ms) | First idle (MiB) | Restart (ms) | Restart idle (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| paperless-ngx v3.6.3 | 168036 | 1255.42 | 83 | 14909 | 542.10 | 14446 | 541.80 |
| Depaper | 220524 | 56.71 | 109 | 785 | 409.70 | 295 | 89.02 |

Depaper took 52.49 seconds longer to restore the export, a gap of
31%. It reached the startup time target on both starts and the idle
memory target on restart only. Both restore samples had no gaps.
The highest sample can miss a short peak. These numbers come from
Docker, which measures memory differently from the operating system's
maximum resident size of a process.

## Rebuild the search index

Use `--index` for a separate, full rebuild of an imported archive.

```sh
for count in 1000 20000 100000; do
    bash comparison/speed/run.sh "$context" reference "$count" --index || break
    bash comparison/speed/run.sh "$context" "$image" "$count" --index || break
done
```

The driver runs `document_index reindex` with the web server stopped.
The time includes starting the command in the container. It runs from
the engine's start time to its finish time and excludes the initial
restore and subsequent checks. A failure stops the trial.

The driver then starts the server on the same volumes. It checks the
archive count and the first page. It searches for the exact reference
of the first, middle and last letter. Each search must return one letter
with the right ID, title suffix and text. This checks what a reader can
find after startup. It cannot tell whether the server did more indexing
when it started.

We used the x86_64 host and limits above on December 30, 2026.
We ran v3.6.3 before Depaper `55a6b674a` at each size. Each time is
for one full rebuild. The target is at most the reference time.

| Documents | Reference (ms) | Depaper (ms) | Target |
| ---: | ---: | ---: | --- |
| 1,000 | 27330 | 692 | Reached |
| 20,000 | 44423 | 2721 | Reached |
| 100,000 | 92854 | 11911 | Reached |

## Import a text PDF and a scan

Use `--import` to test two uploads just after a restore. The first run
creates two small [sample PDFs](../crates/test-documents/README.md#pdf-uploads)
in `target/import-pdfs`. The client checks their digests before sending
either file. To regenerate them, give the example a new directory and use
the resulting files in `target/import-pdfs`.

```sh
for count in 1000 20000 100000; do
    bash comparison/speed/run.sh "$context" reference "$count" --import || break
    bash comparison/speed/run.sh "$context" "$image" "$count" --import || break
done
```

The client checks the archive size and first page before it starts.
It sends `delivery.pdf`, one page of embedded text, then
`inspection.pdf`, ten black and white A4 scans at 200 dpi. The scans
have different room numbers. Each upload uses the administrator's
token and version 10 of the public API.

- **Accepted** runs from the start of the upload until the client has
  the task ID.
- **Finished** runs from the same start until the client sees a successful
  task with the new document ID. It includes the upload, time in the
  queue, processing and polling every 100 ms. For the scan it includes
  text recognition. The table compares the full operation. It gives no separate time or
  ranking for the OCR engine.

Outside the timer, the client checks the number of pages, a phrase in
the content and the order of the ten room numbers. It searches for the
phrase until it finds that one document. Each upload must add a new ID
and increase the count by one. The client downloads the original after
each upload and both originals again after the second upload. Each
download must match the sample byte for byte.

We used the x86_64 host and container limits above on December 30, 2026.
For each size we ran v3.6.3 before Depaper `55a6b674a`. We set automatic
recognition and English on both servers. The Depaper test image included
PDFium, Tesseract 5.5.0, English and orientation data, Liberation fonts
and qpdf 12.2.0. An earlier Depaper trial without qpdf failed during
import. The table shows one upload per file and server at each size.
The target for each time is at most the reference time.

| Documents | PDF | Reference accepted (ms) | Depaper accepted (ms) | Target | Reference finished (ms) | Depaper finished (ms) | Target |
| ---: | --- | ---: | ---: | --- | ---: | ---: | --- |
| 1,000 | Text | 156.60 | 50.57 | Reached | 1693.28 | 373.04 | Reached |
| 1,000 | Ten scans | 25.94 | 62.18 | Missed | 11260.52 | 5553.05 | Reached |
| 20,000 | Text | 298.20 | 526.54 | Missed | 2118.48 | 965.07 | Reached |
| 20,000 | Ten scans | 32.76 | 35.20 | Missed | 11960.90 | 3818.29 | Reached |
| 100,000 | Text | 365.17 | 122.83 | Reached | 2188.71 | 917.94 | Reached |
| 100,000 | Ten scans | 39.16 | 114.94 | Missed | 33672.86 | 7306.24 | Reached |

The initial request took longer than the reference for four of the six
uploads. All six finished sooner. At 100,000 documents, the ten-page scan
took 7.31 seconds from upload to a successful task in Depaper and 33.67
seconds in the reference. The checks of both originals passed at each size.

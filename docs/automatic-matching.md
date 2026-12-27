# Automatic matching

A tag, a correspondent, a document type or a storage path with the rule "Automatic" needs no text. Depaper learns from the documents that have it already, and gives it to new documents that look similar. Everything happens on the server, and no text leaves it.

The first parts are for the people who use it and for administrators. The [last part](#how-it-works) is for developers.

## How many documents it needs

| Documents with the label | 1 | 2 | 3 or 4 | 5 to 9 | 10 to 19 | 20 or more |
| --- | --- | --- | --- | --- | --- | --- |
| New documents with the right correspondent | 43% | 68% | 93% | 97% | 99% | 99% |
| Tags that are found | 3% | 4% | 27% | 46% | 63% | 89% |

These are archives with 200 to 1,000 documents: letters in German and French with a bad text recognition, and public documents in English. [Below](#how-good-it-is) is more about them.

So a correspondent works from about three documents on. A tag needs ten to twenty, because it says less about the words: the letters of one sender look alike, and the documents with the tag "Important" do not. A tag for a clear subject works sooner.

**A sender that is new to the archive is the weak place.** Nobody can learn it, so nothing is the right answer. About one of five such letters got the correspondent of a similar company, mostly in small archives. An inbox tag helps, because then somebody looks at each new document. A higher [limit](#what-a-new-document-gets) helps too.

- **Documents without the label count too.** They show what the label is not. In an archive where every document has the same correspondent, Depaper cannot know when that is wrong.
- **An inbox tag says that nobody has checked a document yet.** Depaper does not learn from such a document. Without an inbox tag, it also learns from its own mistakes until somebody corrects them.

## What a new document gets

The rules for texts come first, see [matching.md](matching.md). After them, and only where a field is still empty:

- **Correspondent, type and storage path:** the most probable one, if Depaper is certain enough. "None" can be the most probable answer too, and then the field stays empty.
- **Tags:** each tag that is more probable than not, with the tags above it.

`PAPERLESS_CLASSIFIER_MATCH_THRESHOLD` says how certain is enough, 0.3 by default. With 0.6, there are fewer wrong values and more empty ones. 0 takes the most probable value each time. The limit does not count for tags.

A new version of a document changes nothing, and neither does a document that is [read again](documents.md#reading-a-document-again).

## With several users

**An answer depends only on what the user can see.** An answer says something about each document and each label that Depaper has learned from. Whoever uploads many texts and looks at their labels could find out which words are in the documents of others, or what their labels are called. No rule for the answers prevents this, so Depaper learns for each user separately, and only from documents and labels that this user can see.

| New document | Depaper learns from |
| --- | --- |
| Its owner is a superuser, or somebody from whom nothing is hidden | All documents and labels |
| It has another owner | The documents and labels that the owner can see |
| It has no owner, so everybody can see it | The documents without an owner, with all of their labels. If nothing in the archive has an owner, or if only superusers may view documents, all documents and labels |
| Its owner has an account that is turned off | It gets nothing |

A [suggestion](documents.md#suggestions) for a document depends on the user who asks, and not on the owner of the document. This user gets the same labels as for an own new document.

This has some consequences:

- **An archive where everybody sees everything has one model**, as an archive with one user has. Nothing in this part matters there.
- **A family that shares everything does best without owners.** Leave the owner of documents and labels empty, and everybody can see and change them. Then there is one model for all, and it learns from everything. If the documents have owners and are shared with each user or with a group, it also works. But a new document without an owner, for example from a scanner, then gets only what the others without an owner teach.
- **A new user begins with the labels of the documents without an owner.** Everybody can see these documents, so what Depaper has learned from them can help everybody. Without such documents, a new user gets no automatic labels until the first training of an own model. The closed documents of others do not help, also if they are from the same companies.
- **A label that the owner cannot see is never given.** For the own model of a user, a visible document with a hidden label is an example of "something else". The model for the documents without an owner knows the hidden label. If it is the best one for a text, it still takes its share of the certainty. The best visible label is given only if it is above the limit then, and mostly the field stays empty.
- **Two labels can have the same name**, for example when two users each have one for the same power company. Somebody who sees both gets the own one, and Depaper learns from the documents of both as if they were one label. Upper and lower case do not matter. Without the permission to view this kind of label, the names play no part.
- **An inbox tag that the user cannot see does not count.** The document is an example like the others.
- **After a change of the rights, the own model of a user can be silent for some time.** With each model, Depaper keeps a checksum of the documents that the user could see, with the times when they were added. If it is another one now, new documents get no labels from this model until the next training, only those from the documents without an owner. This also happens when a document that the model knows is removed for good, and when the database comes back from a backup. A document in the trash stays in the model until the next training.

Whoever may see the tasks of the server sees when it has learned, and so that a document or a label has changed. A task does not say more.

A new document says something to everybody who can see it. If somebody can put documents into the archive of another user, for example with a mail to an address that Depaper reads, and can also see them there, their labels tell something about the documents of this user.

The labels of a document without an owner can be hidden from somebody. Depaper gives them to a new document without an owner nevertheless, because everybody who can see this document also sees the numbers of its hidden labels.

## When it learns

| Setting | Default | Meaning |
| --- | --- | --- |
| `PAPERLESS_TRAIN_TASK_CRON` | `5 */1 * * *` | When the server learns, see [regular jobs](settings.md#regular-jobs). `disable` turns it off. |
| `PAPERLESS_MODEL_FILE` | `classification_model.pickle` in the data directory | Where it keeps what it has learned. Depaper replaces the ending with `.depaper`, and makes a folder with this name. |
| `PAPERLESS_CLASSIFIER_MATCH_THRESHOLD` | 0.3 | See above. |

An administrator can also start it with the command `document_create_classifier`, or through the API with the task `train_classifier`.

- **The schedule only looks.** A training gets into the list of tasks when a document or a label has changed since the last time, or when no label uses the rule "Automatic" anymore and the files have to go. So the list has no entry for each hour without news. While the server builds a new search index, it does not look, because both need much memory. The next look is an hour later with the usual schedule.
- If you start a training and nothing is new, it does nothing and succeeds.
- If all documents have an inbox tag, or there is none at all, a training that you start fails with this reason. The last model stays.
- If a new document needs a model and there is none that it may use, the server does not wait for the schedule. It looks at once. After that, it rests for 15 minutes, or for nine times as long as the last training, if this is longer. It does not do this if the schedule is off.
- The server also looks once after its start, as soon as the search index is complete. So it learns at once after a [takeover](migration.md). It cannot use the file of paperless-ngx, does not open it and does not change it.

**With several users, a training makes one model after the other.** The one for superusers and the one for documents without an owner come first. Then come the models of single users, with two limits:

- It looks at 20 models at most.
- After six minutes with models of single users, it begins with no other one. With the usual schedule, this is about a tenth of the time.

The next training goes on with the others, so each user has a turn. Users that no training has looked at come first, and then those whose turn is the longest time ago. A user takes part who got a new document since the start of the server, or who has one of the newest documents.

A user whose turn has not come keeps the last model as long as the rights are the same, and otherwise gets the labels from the documents without an owner. This is no error. The tasks do not say it, and the log says it only at the level `debug`. In most archives, all models are ready after some seconds. The hard case is a large archive that many users share while each of them also has some private documents: then each one needs a model of nearly all documents, and 100,000 of them need one to four minutes.

Imports and searches go on meanwhile. The training has a place of its own beside the other tasks, and the lowest priority for the processor. A stop of the server ends it at once, and the last model stays.

### Memory

The training may use a quarter of the memory of the computer, or of the container if that has a limit: at least 128 MB, and never more than 768 MB. 100,000 documents with 4,400 labels need 340 MB, 90 seconds of one processor of a usual server, and a file of 18 MB. 6,000 documents with 1,000 labels need less than 60 MB and five seconds. If the memory is not enough, or if the system ends the process because the computer has none left, the last model stays, and the log has the reason.

These numbers are for one model. Only one is learned at a time, so several users need more time and not more memory.

The server itself keeps a model in memory after the first document that needs it. This is about the size of its file: 0.3 MB with 200 letters, 4.6 MB with 6,000 documents, and 18 MB with 100,000. All of them together need 64 MB at most. The one that was not used for the longest time goes first, and the server reads it again when it needs it.

### Time for each new document

Before each answer, the server asks the database which documents the user can see, because a right can have changed. With 100,000 documents, this needs 20 to 70 milliseconds, also with 500 users. The answer itself needs less than one. Without a label that uses the rule "Automatic", nothing is asked.

### The files

Each model is a file in the folder. There are 100 at most, with 256 MB together. The one that was not used for the longest time goes first, and one that nobody has used for 90 days goes with the next training. The name of a file does not say for whom it is.

Two servers with the same database need the same folder. Otherwise only the server that ran the training has the new model.

A file has numbers in place of words. Whoever gets it can still try which words are in the documents, so it is as secret as the documents, and only the account of the server can read it. It needs no backup, because the server can always learn again.

The server signs a file and its name with a key that it derives from `PAPERLESS_SECRET_KEY`. It does not use a file that is damaged, that somebody else has written, that belongs to another user, or that comes from another version of Depaper with another form. Then the log has an error, new documents get no automatic labels, and the next training writes a new file. This also happens after a change of `PAPERLESS_SECRET_KEY`. The command needs the same key as the server.

## How good it is

Both programs learned from the same documents, with their default settings, and were asked about others. Nobody had used these documents for any choice before. All numbers are percent.

| | | v3.6.3 | Depaper |
| --- | --- | --- | --- |
| **Letters in German**, 197 learned and 200 asked | Correspondent: right / wrong / empty | 82.5 / 7.5 / 10.0 | 94.5 / 3.0 / 2.5 |
| | Type: right / wrong | 79.0 / 21.0 | 95.5 / 4.5 |
| | Tags: found / wrong ones among the given | 72.4 / 8.1 | 83.3 / 6.5 |
| **Public documents in English**, 200 learned and 200 asked | Correspondent: right / wrong / empty | 75.5 / 17.5 / 7.0 | 84.0 / 1.5 / 14.5 |
| | Type: right / wrong | 87.0 / 13.0 | 88.5 / 11.5 |
| | Tags: found / wrong ones among the given | 5.4 / 0 | 3.8 / 0 |

- Nothing is the right answer for a letter of an unknown sender, and counts as right.
- Depaper leaves more correspondents empty in the second archive, because it gives a name only when it is certain enough. An empty field is easy to see, and a wrong name is not. For 29 documents, it gave nothing although a name was right. v3.6.3 gave 9 of them the right name and 12 a wrong one, and left 8 empty.
- The second archive has 94 tags, and most of them are on one or two documents. Neither program can learn them.
- The letters are invented, by 60 companies in eight trades. The text has 30 wrong characters in 1,000, a third of the letterheads are missing, and some letters have pages of conditions. The public documents are from the US Federal Register of 2024. Real archives are different, so your numbers will be too.

### The price of separate models

Each user has about the quality of an archive with the number of documents that this user sees. Each of these archives belongs once to one user, and once to four users who have a quarter each and see nothing of the others. These four have own labels for the same companies.

| | Correspondent: right / wrong / empty | Type: right / wrong | Tags: found / wrong ones among the given |
| --- | --- | --- | --- |
| 500 letters in German, one user | 97.7 / 0.1 / 2.2 | 99.9 / 0.1 | 91.3 / 7.8 |
| The same, four users | 87.3 / 2.9 / 9.8 | 89.9 / 10.1 | 74.2 / 8.1 |
| 1,000 public documents in English, one user | 90.3 / 3.1 / 6.5 | 95.5 / 4.5 | 47.3 / 13.8 |
| The same, four users | 81.5 / 4.1 / 14.5 | 87.7 / 12.3 | 40.0 / 6.0 |
| 6,000 public documents in English, one user | 96.9 / 2.1 / 1.0 | 98.3 / 1.7 | 57.2 / 11.8 |
| The same, four users | 92.6 / 3.1 / 4.3 | 95.6 / 4.4 | 51.8 / 8.2 |

This is the price for an archive that tells nobody what others have. Users who share their documents and labels do not pay it.

### Other measurements

Other measurements decided how the learner works. The first 2,000 characters of a text gave better results than 5,000 (90.5 and 88.3 percent of the right correspondents), and a part from the end of the text did not help.

## Differences from paperless-ngx

- The method is another one, so a single document can get another label.
- What it has learned is in a folder of its own.
- After a new version of a document, Depaper learns from its newest text. v3.6.3 stays with the first one.
- The server also looks after its start whether there is something to learn, and does not wait for the schedule.
- A run of the schedule without anything new leaves no task. v3.6.3 writes one for each run.

## How it works

[`depaper-learning`](../crates/learning/src/lib.rs) knows texts and labels, and neither a database nor a file. [`automatic/`](../crates/core/src/automatic/mod.rs) in the core reads the documents, keeps the models, and decides [who gets the answers of which one](../crates/core/src/automatic/view.rs). The import asks it in `add_fitting`, together with the [rules](matching.md#how-it-works).

**The words.** The first 2,000 characters of a text count. The [search](search.md) has the same words, so the forms of a word are one word in the languages that it knows. Each word becomes a number with 20 bits. A rare word counts more than a frequent one, and a second use in the same text counts less than the first.

**The learner.** Each label gets a weight for each word, and the sum of the weights says whether a text needs the label. This is a linear support vector machine, the usual method for sorting texts. For correspondents, types and paths, "none" is learned like a label. A text without any known word is an example that has no label. Everybody who writes a different method can compare it with the measurements here.

- For each label, the documents with it are compared with ten times as many others, and at least 500. Half of these are the ones that look most similar.
- The same documents always give the same model.

**The confidence.** The scores of all labels of a group become shares that together are 1. "None" has at least a fixed score there, so a text that looks like nothing in the archive gets nothing. A label with `n` documents never gets more than `n / (n + 1)`.

**The process.** A [child process](../crates/child/src/lib.rs) without rights on files and on the network learns, because a limit for the memory needs a process. The server sends it the texts in portions of 200 documents, and asks it to go on until nothing is left. One answer needs about 0.2 seconds, so a stop does not wait.

**What a model may know.** The tests compare the models of an archive with and without the private documents and labels of others. The model of a user, and the one for documents without an owner, must be the same bit for bit. Keep it so: a number that is counted over the whole archive, such as how rare a word is, already tells something about hidden documents.

- The IDs of all visible documents are read before the training, and nothing else is learned, also if somebody gets a right meanwhile. The checksum is over these IDs. Documents behind the last one are new and do not count, and neither do the ones that were in the trash.
- The model of a user also becomes silent when one of its labels is hidden now.
- In the model for documents without an owner, equal names stay apart, because a name can be hidden from somebody. So this model can answer everybody. A user gets only the visible labels from it.

**When something is new.** Each file also has a checksum over the documents, their labels, and the version of the learner. If it is the same, there is nothing to learn.

### Measure it

```sh
cargo run --release -p depaper-test-documents -- letters german 60 30 1 700 > letters.jsonl
head -500 letters.jsonl > learn.jsonl
tail -200 letters.jsonl > ask.jsonl
LANGUAGE=de COUNTS=1 cargo run --release -p depaper-learning -- learn.jsonl ask.jsonl
```

This makes 700 invented letters of 60 senders, where 30 of 1,000 characters are wrong. It learns from 500 of them and asks for the labels of the others. `COUNTS=1` shows the results by the number of documents of a label. [`main.rs`](../crates/learning/src/main.rs) has the other options, for example for the length of the texts. Never use real documents for a measurement that you publish.

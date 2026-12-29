# Rules for new documents

Each tag, correspondent, document type and storage path can have a rule for the text of a document. A new document gets the objects whose rules fit. This page explains the rules for the people who write them, and for administrators. The [last part](#how-it-works) is for developers.

## When the rules run

The rules run once for each new document, as soon as its text is known. A new version of a document changes nothing, and neither does a document that is [read again](documents.md#reading-a-document-again).

- **Tags:** the document gets each tag that fits, with the tags above it.
- **Correspondent, type and storage path:** the document gets the first one that fits, in the order of the names. If the upload has named one already, that one stays.
- **Only what the owner may see counts.** A tag that belongs to somebody else and is not shared with the owner of the document is left out. A document without an owner can get everything.

The files get their names after that. So a template can use a label that a rule has found.

The rule "Automatic" has no text and learns from other documents, see [automatic-matching.md](automatic-matching.md). It fills only what the other rules leave empty.

To try changed rules on stored documents, use [`document_retagger --suggest`](commands.md#apply-matching-rules-again). When several names fit a single field, the command needs `--use-first` to pick one.

## The rules

| Rule | In the API | A document fits if |
| --- | --- | --- |
| Any word | 1 | one of the words is there |
| All words | 2 | all of the words are there, in any order |
| Exact text | 3 | the text is there as it is written, with the same spaces |
| Regular expression | 4 | the expression finds something |
| Similar text | 5 | a part of the text is similar by at least 90 percent |

A rule without a text fits nothing. Large and small letters are the same, unless the rule says that they matter.

### Words and exact texts

- Spaces separate the words. `"Example Company"` in double quotes is one term. The words in it can have any amount of white space between them in the document, also a line break.
- A term must not have another letter or digit beside it. `rent` does not fit `rental` or `rent_2`, but it fits `rent-2` and `rent.`.
- A term that begins or ends with another sign needs nothing there. `C++` and `Inc.` fit wherever they stand.
- All other signs have no meaning. `*` is a star.
- `ß` and `ẞ` are the same letter, and `ss` is something else. `i`, `I`, `İ` and `ı` are the same.
- `é` can be one character, or an `e` with an accent behind it. A person sees no difference, and for a rule they are different.

### Similar texts

This rule helps with mistakes of the text recognition. Depaper leaves out all signs that are no letter, digit or `_`. Then it compares the rule with each section of the document that has the same length. Nine of ten characters must be there in the same order. A rule with fewer than ten characters has no room for a mistake.

All rules of this kind together may use the processor for one minute for each document. Usual rules need a small part of a second, also with thousands of them. Only long rules with few different letters come near to it, in a text of many megabytes with the same letters. After that minute, the log names the rules that have no answer.

### Regular expressions

The syntax is the one of Python, with its common extensions: lookahead, lookbehind, references, `\p{L}` and possessive repetitions. The expression can fit anywhere. `^` and `$` are the beginning and the end of the whole text, and a point is every character but a line break. `(?m)` and `(?s)` change that.

Depaper does not know a few rare parts:

- a number of mistakes such as `(rent){e<=1}`, more than 1,000 repetitions, and a repetition behind something without a length, for example `\b?`, `$?` or `(?=a)?`
- characters by their names (`\N{EURO SIGN}`), whole characters (`\X`), `(?a)`, and sets with `--` or `&&`
- recursion, a condition about a group that is still open, and a reference to a name that two groups have
- a lookbehind of variable length that has a possessive repetition in it.

The interface and the API refuse such an expression when somebody saves it, and name the part. An expression from an old installation can still have one. The log of the takeover names the labels. It stays, and its rule fits nothing. The log has an error with its name for each new document.

**An expression can take too long.** Some expressions need more time than anybody has, and it depends on the text whether that happens. So the search for one expression in one document ends after a time, and the rule does not fit then. The log has a warning with the expression.

- `PAPERLESS_MATCH_REGEX_TIMEOUT_SECONDS` is this time, 0.1 seconds by default. It is the time of the processor. A busy server searches longer on the clock, and finds the same. The preparation of the expression does not count.
- All expressions of one document together have a hundred times as much. Depaper tries those first that cannot take long. If the time is over, the others are not tried, and the log names their rules.
- If the search ends for another reason, for example with a fault in a library, only this rule does not fit, and the log names it.

## Differences from paperless-ngx

- A term that begins or ends with a sign fits before a space. In v3.6.3, `Inc.` fits only if a letter follows, and `C++` fits nearly nowhere.
- `" "`, a space in quotes, fits nothing. In v3.6.3 it fits each document.
- If several correspondents, types or paths fit, the first one of the alphabet wins, as in the lists. In v3.6.3, the database decides whether large letters come before small ones.
- A rule for words cannot become a regular expression if its text is none. v3.6.3 accepts that, and the rule never fits.
- The limit counts the time of the processor and not the time on the clock, and there is one for all expressions together.
- The rare parts of expressions above.

Everything else gives the same result. The suite in [`comparison/`](comparison.md) asks both programs.

## How it works

[`depaper-matching`](../crates/matching/src/lib.rs) knows rules and texts, and no database. [`matching.rs`](../crates/core/src/matching.rs) in the core reads the rules that one user may see. The import calls it in `add_fitting`, before the files get their names and outside of the transaction that creates the document. A suggestion or a look at old documents can ask the same way.

A document can have megabytes of text, and an archive can have thousands of rules. So no rule goes through the text alone:

- **Words and exact texts:** one search finds all terms of all rules at once.
- **Similar texts:** an index has the places of each triple of characters. A part of the text with few mistakes has most triples of the rule at nearly the same distance. Only such parts are compared.
- **Expressions:** Depaper translates them for two libraries. [`regex-automata`](https://docs.rs/regex-automata) needs time only in proportion to the text, and does all that need no lookaround and no reference. [`fancy-regex`](https://docs.rs/fancy-regex) does the rest. Its time can grow without a limit, and a thread cannot be stopped. So all expressions run in a [child process](../crates/child/src/lib.rs), which ends itself when the time is over.
- **A wider expression first:** the borders of words (`\b`) are slow in texts with letters such as `ü`, and lookaround always is. Without them, an expression finds at least as much, and fast. So Depaper searches for this wider one first. If it finds nothing, the rule does not fit. Otherwise the exact expression looks at the places that were found.

2,000 rules of all kinds together, and a text of 2 MB, need about two seconds of one processor. A usual letter has a thousandth of this text.

# Languages and translations

Issue: [#179](https://github.com/stokaro/depaper/issues/179). Date: 2026-12-24.

Approval: the owner asked on 2026-12-24 to work through the backlog, the record follows the recommendation of the issue, and the owner gives feedback after a test of the whole result.

## Decision

| Question | Decision |
| --- | --- |
| Languages of the first release | English, and the languages that a person can check. At the moment this is German. This is option B of the issue. |
| When a language is a normal choice | From 95 percent of the texts on. Below, the list of languages names the percentage. |
| Tool for translators | The files in the repository, with the commands of `pnpm texts`. No hosted service. |

The issue names French as another example for the first release. Nobody has offered to check it yet, so it is not there. Each further language can come later with a pull request that has only its two files. Option C, all 38 languages from a language model and marked as unchecked, stays possible for a language that finds a person to check it.

## How it works

- There is one catalog for the interface and one for the server, both in the format [Fluent](web-stack.md#smaller-choices). [translations.md](../translations.md) is the guide for translators.
- **The key of a text is fixed, and an old translation is marked in its file.** `pnpm texts changed <name>` writes the former English text into the comment above each translation. The builds of the interface and of the server leave out an entry with this mark, so users see the English text. The other way is a new key for each new meaning. Then the translator would not see the former translation, and a corrected comma would not differ from a new meaning.
- **Nobody notices by itself that a meaning has changed.** The author of the English text decides. A checksum of each English text would ask for this decision with every small correction, and each new text would change one more common file.
- **A page loads its own texts, and translators do not notice it.** Each language stays one file in the repository. The build cuts it into the texts that the interface needs at its start, and those of each page and each dialog that loads later. Until 2026-12-27, all English texts were in the start, 20 KB, also for a user with another language, and each new page made them more ([#467](https://github.com/stokaro/depaper/issues/467)). The other way is one file for each page in the repository. Then translators would work with 40 files for each language, and somebody would have to decide where a common text belongs.
- **The stored code of a language stays.** A user who comes from an existing installation can have one of 38 codes. Without a translation, the texts are English, and dates and numbers follow the code.
- **Dates follow the first language of the browser, and texts the first one with a translation.** Many browsers name French and then American English. The texts are English then, and 03/04 stays the third of April. The first language that the browser itself knows decides, also when Depaper does not list it, such as Hebrew or Thai. If the date field cannot use its form, dates are British, or American where the month comes first.
- **English of other regions follows the order of the date.** The codes have only `en-us` and `en-gb`. A browser gets `en-us` only if its region writes the month first. `en-AU` gets `en-gb`, because 03/04 is the third of April there. So do `en-CA` and `en-ZA`, which write the year first.
- **A region keeps its own order.** Taiwan begins with the year, and Hong Kong with the day. The table of the reference in #178 begins Turkish and Arabic dates with the year too. But Turkey and the Arabic countries write the day first, and with that form `090324` would be 24 March 2009. So the field begins with the day for `tr-tr` and `ar-ar`, like the dates in the lists. `2024-03-09` and `20240309` still work.
- **The calendar is always the Gregorian one.** Browsers write Persian dates in the Persian calendar. A document would then have another year in the list than in the field where it is typed. The field takes years from 1500 to 2999, so nobody stores a year of the Persian or the Islamic calendar by mistake.
- **Some browsers do not know each language.** Chromium has no names of months in Belarusian and Luxembourgish. It would take the language of the computer, so the interface names a language to use instead: German for Luxembourgish, and English for all others.

## Consequences

- The marks need care in a review: does a changed English text have another meaning?
- The percentage counts entries. It does not say how good a translation is.

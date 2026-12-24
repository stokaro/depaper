# Translations

This page is for people who translate Depaper. You need no programming. The texts are in files, and each language has one file in each of the two catalogs:

| Catalog | Folder | What it has |
| --- | --- | --- |
| Interface | [`web/locales`](../web/locales) | everything that users see after the sign-in |
| Server | [`crates/texts/locales`](../crates/texts/locales) | the sign-in pages and the error messages of the API |

## Before you begin

**Never use the texts of paperless-ngx.** Its translations are a part of its source, which has another license. So do not take them as a file, do not load them into a translation memory, and do not show them to a language model as an example. Do not look up how paperless-ngx says something. Translate the English text of Depaper, with the comment above it.

A public word list with a free license is fine. Name it in your pull request, and in the table [below](#word-lists).

Each pull request confirms where the texts come from, in the section "Independence", the same as for code. If you have read the source of paperless-ngx or worked on its translations, please do not translate Depaper. [CONTRIBUTING.md](../CONTRIBUTING.md#have-you-read-the-paperless-ngx-source) has the reasons.

## The files

A file is named after the language, for example `de.ftl`. Only Portuguese and Chinese have the region too, because Depaper knows two kinds of each: `pt-BR.ftl`, `pt-PT.ftl`, `zh-CN.ftl` and `zh-TW.ftl`. English is the source of all others, and `en.ftl` serves both kinds of English.

The format is [Fluent](https://projectfluent.org/fluent/guide/). An entry has a name, an equals sign and the text:

```ftl
# At a document that somebody else has changed. $fields has the names of the fields.
conflict = Somebody else has changed the same field: { $fields }
```

- Translate only what is behind the equals sign. The name stays.
- The comment says where the text appears and what a placeholder means. If a comment is missing and the text is not clear, ask in an issue. The answer then becomes a comment.
- A placeholder such as `{ $fields }` stays as it is. You can put it at another place in the sentence, and use it more than once.
- A text with a number has a form for each kind of number. Your language can need other forms than English. [This table](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html) has the names of the forms. The one with the star counts when no other fits:

  ```ftl
  document-count =
      { $count ->
          [one] { $count } dokument
          [few] { $count } dokumenty
         *[many] { $count } dokumentów
      }
  ```

- A text is only text. A tag such as `<b>` appears on the page as it is.
- Write short and plain sentences. Buttons have little room, and a phone has less.
- Dates, numbers and the names of languages come from the browser. They are not in the files.

A text without a translation appears in English. So a file does not have to be complete.

## Translate

You need [Node.js and pnpm](../web/README.md#work-on-it) for the commands. Without them, edit the files on GitHub. The checks of the pull request name what is wrong.

```sh
cd web
pnpm install
pnpm texts                    # how much of each language is translated
pnpm texts missing de         # the English texts that German does not have, with their comments
pnpm check                    # names unknown texts and wrong placeholders
VITE_LANGUAGE=de pnpm dev     # shows the interface in German at http://localhost:5173
```

For a new language, create the file with its name in both folders. Nothing else has to change. `pnpm texts missing pl` prints everything that belongs into the two files. A language is a normal choice from 95 percent on. Below that, the list of languages says how much is translated.

## When an English text changes

A new wording with the same meaning needs nothing else. With another meaning, the translations are wrong. The person who changes the English text marks them, before the commit:

```sh
pnpm texts changed conflict
```

This writes the former English text above each translation:

```ftl
# OLD: Somebody has changed this field: { $fields }
conflict = Jemand hat dieses Feld geändert: { $fields }
```

Depaper does not show an old translation. Users see the English text until a translator has looked at it. Correct the text and remove the line with `OLD:`. If the translation is still right, this command removes the line:

```sh
pnpm texts confirm de conflict
```

## Test languages

Two languages exist only while working on the interface. `VITE_LANGUAGE=en-XA pnpm dev` shows longer texts with marked letters. A text without marks is not in the catalog, and a text that is cut off has too little room. `ar-XB` shows the interface from right to left.

## Word lists

No translation uses a word list yet.

| List | License | Used for |
| --- | --- | --- |

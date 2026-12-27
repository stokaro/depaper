import { english } from 'virtual:texts';
import { FluentBundle, FluentNumber, FluentResource, type FluentVariable } from '@fluent/bundle';
import { catalogFor, intlCodes, standardCode } from './languages.ts';
import type { Messages } from './messages.ts';

export type MessageId = keyof Messages;
/** The texts without placeholders. */
export type PlainMessageId = {
  [Id in MessageId]: Messages[Id] extends undefined ? Id : never;
}[MessageId];

/** Looks up a text. A text with placeholders needs their values as second argument. */
export type Translate = <Id extends MessageId>(
  id: Id,
  ...values: Messages[Id] extends undefined ? [] : [Messages[Id]]
) => string;

/** Texts in the format of Fluent: those of a language, and the English ones that it does not have. */
export interface Texts {
  own: string;
  english: string;
}

export interface Language {
  /** The wanted language, for example `vi-vn`. Dates and numbers follow it, also when the texts have another. */
  code: string;
  /** The language that the texts really have, for the page and for screen readers, for example `en-US`. */
  locale: string;
  direction: 'ltr' | 'rtl';
  /** The codes for the functions in `Intl` that write numbers and sort names. */
  formats: string[];
  text: Translate;
  /** Adds the texts of a part before the part appears, so nothing has to render again. */
  add: (texts: Texts) => void;
}

const rightToLeftScripts = new Set(['Arab', 'Hebr', 'Syrc', 'Thaa', 'Nkoo', 'Adlm']);

export function directionOf(code: string): 'ltr' | 'rtl' {
  return rightToLeftScripts.has(new Intl.Locale(code).maximize().script ?? '') ? 'rtl' : 'ltr';
}

/** The words around a number choose its plural form. Its signs follow the wanted language. */
class LocalNumber extends FluentNumber {
  private readonly format: Intl.NumberFormat;

  constructor(value: number, format: Intl.NumberFormat) {
    super(value);
    this.format = format;
  }

  override toString(): string {
    return this.format.format(this.value);
  }
}

function bundle(code: string, source: string): FluentBundle {
  const result = new FluentBundle(code);
  result.addResource(new FluentResource(source));
  return result;
}

/**
 * Puts a catalog in front of the English one, so that a missing text appears in English. `spoken` is the
 * language of the catalog, if it is another one than the language of the dates.
 */
export function createLanguage(code: string, source?: string, spoken = code): Language {
  const isEnglish = catalogFor(spoken, ['en']) !== undefined;
  const locale = source !== undefined || isEnglish ? standardCode(spoken) : 'en-US';
  const own = source === undefined ? undefined : bundle(locale, source);
  const fallback = bundle('en', english);
  const bundles = own ? [own, fallback] : [fallback];
  const formats = intlCodes(code);
  const numbers = new Intl.NumberFormat(formats);
  return {
    code,
    locale,
    direction: directionOf(locale),
    formats,
    text: (id, ...[values]) => {
      const shown = Object.fromEntries(
        Object.entries<string | number>(values ?? {}).map(([name, value]): [string, FluentVariable] => [
          name,
          typeof value === 'number' ? new LocalNumber(value, numbers) : value,
        ]),
      );
      for (const candidate of bundles) {
        const pattern = candidate.getMessage(id)?.value;
        if (pattern) return candidate.formatPattern(pattern, shown);
      }
      // The build finds the texts of each part. The tests fail when a message stands in the console.
      console.error(`There is no text ${id}`);
      return id;
    },
    add: (texts) => {
      own?.addResource(new FluentResource(texts.own));
      fallback.addResource(new FluentResource(texts.english));
    },
  };
}

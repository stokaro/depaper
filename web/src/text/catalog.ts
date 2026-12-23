import { FluentBundle, FluentResource, type FluentVariable } from '@fluent/bundle';
import english from '../../locales/en.ftl?raw';
import type { Messages } from './messages.ts';

export type MessageId = keyof Messages;

/** Looks up a text. A text with placeholders needs their values as second argument. */
export type Translate = <Id extends MessageId>(
  id: Id,
  ...values: Messages[Id] extends undefined ? [] : [Messages[Id]]
) => string;

export interface Language {
  /** Language and region that the texts, dates and numbers follow, for example `de-AT`. */
  code: string;
  direction: 'ltr' | 'rtl';
  text: Translate;
}

const rightToLeftScripts = new Set(['Arab', 'Hebr', 'Syrc', 'Thaa', 'Nkoo', 'Adlm']);

function directionOf(code: string): 'ltr' | 'rtl' {
  return rightToLeftScripts.has(new Intl.Locale(code).maximize().script ?? '') ? 'rtl' : 'ltr';
}

/**
 * Finds the first wanted language that has a catalog: with its region first,
 * then without. The region stays in the answer, because dates follow it.
 */
export function chooseLanguage(
  wanted: readonly string[],
  available: readonly string[],
): { catalog: string; code: string } {
  for (const code of wanted) {
    const parts = code.split('-');
    for (let length = parts.length; length > 0; length -= 1) {
      const candidate = parts.slice(0, length).join('-').toLowerCase();
      const catalog = available.find((name) => name.toLowerCase() === candidate);
      if (catalog) return { catalog, code };
    }
  }
  return { catalog: 'en', code: 'en-US' };
}

function bundle(code: string, source: string): FluentBundle {
  const result = new FluentBundle(code);
  result.addResource(new FluentResource(source));
  return result;
}

/** Puts a catalog in front of the English one, so that a missing text appears in English. */
export function createLanguage(code: string, source?: string): Language {
  const bundles = [...(source ? [bundle(code, source)] : []), bundle(source ? 'en' : code, english)];
  return {
    code,
    direction: directionOf(code),
    text: (id, ...[values]) => {
      for (const candidate of bundles) {
        const pattern = candidate.getMessage(id)?.value;
        if (pattern)
          return candidate.formatPattern(pattern, (values ?? {}) as Record<string, FluentVariable>);
      }
      return id;
    },
  };
}

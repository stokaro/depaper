import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';

/** How the server finds the documents of a label. The names are the ones of the API. */
export interface Matching {
  matching_algorithm: number;
  match: string;
  is_insensitive: boolean;
}

interface Rule {
  /** The number in the API. */
  id: number;
  name: MessageId;
  help: MessageId;
  /** The rule compares the text of a document with a pattern of the user. */
  hasPattern: boolean;
}

/** All rules, in the order of the list. */
export const matchingRules = [
  { id: 6, name: 'matching-automatic', help: 'matching-automatic-help', hasPattern: false },
  { id: 1, name: 'matching-any', help: 'matching-any-help', hasPattern: true },
  { id: 2, name: 'matching-all', help: 'matching-all-help', hasPattern: true },
  { id: 3, name: 'matching-exact', help: 'matching-exact-help', hasPattern: true },
  { id: 4, name: 'matching-expression', help: 'matching-expression-help', hasPattern: true },
  { id: 5, name: 'matching-similar', help: 'matching-similar-help', hasPattern: true },
  { id: 0, name: 'matching-none', help: 'matching-none-help', hasPattern: false },
] as const satisfies readonly Rule[];

export const ruleOf = (id: number) => matchingRules.find((rule) => rule.id === id);

/** What a new label begins with. */
export const newMatching: Matching = { matching_algorithm: 6, match: '', is_insensitive: true };

/** A rule in one line, for a list. Without its pattern, a rule finds nothing. */
export function useMatchingText(): (matching: Matching) => string {
  const { text } = useLanguage();
  return ({ matching_algorithm: id, match }) => {
    const rule = ruleOf(id);
    if (!rule) return '–';
    if (!rule.hasPattern) return text(rule.name);
    return match ? text('matching-short', { rule: text(rule.name), pattern: match }) : '–';
  };
}

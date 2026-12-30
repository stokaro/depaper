import type { ModelSuggestions, Suggestions } from '../api/client.ts';
import type { Names } from './names.ts';
import type { OwnFields } from './save-document.ts';

/** The fields that can have suggestions. */
export type SuggestedField = 'created' | 'correspondent' | 'document_type' | 'storage_path' | 'tags';

/** What the user can still take: IDs, and days for the date. */
export type Offers = { [Name in SuggestedField]: (Name extends 'created' ? string : number)[] };

/** The values that made room for an offer. A tag makes no other one go. */
export type Replaced = { [Name in Exclude<SuggestedField, 'tags'>]?: Offers[Name][number] } & {
  title?: string;
};

/** Keep the order within each source and offer a shared value only once. */
export function joined(local: Suggestions | undefined, model: ModelSuggestions | undefined) {
  if (!model || !local) return model ?? local;
  const both = <T>(a: T[], b: T[]) => [...new Set([...a, ...b])];
  return {
    tags: both(local.tags, model.tags),
    correspondents: both(local.correspondents, model.correspondents),
    storage_paths: both(local.storage_paths, model.storage_paths),
    document_types: both(local.document_types, model.document_types),
    dates: both(local.dates, model.dates),
  };
}

export const noOffers: Offers = {
  created: [],
  correspondent: [],
  document_type: [],
  storage_path: [],
  tags: [],
};

/**
 * Leaves out what the document has already, also as an entry that is not saved. An ID without a name says
 * nothing to the user: the label is newer than the names on this page, or somebody has deleted it.
 *
 * A value that made room for an offer comes first, where it always fits into the line. So one click brings it back.
 */
export function offersOf(
  answer: Suggestions,
  values: Pick<OwnFields, SuggestedField>,
  names: Pick<Names, 'correspondent' | 'document_type' | 'storage_path' | 'tag'>,
  replaced: Replaced = {},
): Offers {
  const known = (ids: number[], items: ReadonlyMap<number, unknown> | null | undefined) =>
    ids.filter((id) => items?.has(id));
  const others = <Value>(found: Value[], before: Value | undefined, now: unknown): Value[] => {
    const all = before === undefined || found.includes(before) ? found : [before, ...found];
    return all.filter((value) => value !== now);
  };
  return {
    created: others(answer.dates, replaced.created, values.created),
    correspondent: others(
      known(answer.correspondents, names.correspondent),
      replaced.correspondent,
      values.correspondent,
    ),
    document_type: others(
      known(answer.document_types, names.document_type),
      replaced.document_type,
      values.document_type,
    ),
    storage_path: others(
      known(answer.storage_paths, names.storage_path),
      replaced.storage_path,
      values.storage_path,
    ),
    tags: known(answer.tags, names.tag).filter((id) => !values.tags.includes(id)),
  };
}

/** How many offers there are in the fields that the page shows. */
export const countOf = (offers: Offers, fields: SuggestedField[]): number =>
  fields.reduce((count, name) => count + offers[name].length, 0);

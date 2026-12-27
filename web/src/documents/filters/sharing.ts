/** What the menu of the owner and the sharing means, and how it stands in the address (#149). */

import type { Filters } from '../list-address.ts';
import type { Read } from './choices.ts';

/**
 * - `all`: every document that the user can see
 * - `of`: the documents of these users
 * - `not-of`: the documents of everybody else. For the own ID, this is "shared with me"
 * - `shared-by`: the documents of these users that somebody else can see too
 * - `nobody`: the documents without an owner
 */
export type SharingKind = 'all' | 'of' | 'not-of' | 'shared-by' | 'nobody';

export interface SharingChoice {
  kind: SharingKind;
  users: readonly number[];
  /** Leaves out the documents without an owner. Only for `all` and `not-of`. */
  hidesUnowned: boolean;
}

export const everything: SharingChoice = { kind: 'all', users: [], hidesUnowned: false };

export const canHide = ({ kind }: Pick<SharingChoice, 'kind'>): boolean =>
  kind === 'all' || kind === 'not-of';

const kinds = {
  owner__id__in: 'of',
  owner__id: 'of',
  shared_by__id: 'shared-by',
  owner__id__none: 'not-of',
} as const;

/** Undefined for a value that is no list of numbers. The page then shows it as it is. */
function idsIn(value: string): number[] | undefined {
  const parts = value.split(',').map((part) => part.trim());
  return parts.every((part) => /^\d{1,15}$/.test(part)) ? parts.map(Number) : undefined;
}

export function readSharing(filters: Filters): Read<SharingChoice> {
  const { owner__isnull: isUnowned } = filters;
  if (filters.owner__id && filters.owner__id__in)
    return { choice: everything, names: [], replaced: ['owner__id__in', 'owner__id'] };
  for (const [name, kind] of Object.entries(kinds)) {
    const users = idsIn(filters[name] ?? '');
    if (!users?.length) continue;
    const hidesUnowned = kind === 'not-of' && isUnowned === 'false';
    return {
      choice: { kind, users, hidesUnowned },
      names: [name, ...(hidesUnowned ? ['owner__isnull'] : [])],
    };
  }
  if (isUnowned === undefined) return { choice: everything, names: [] };
  const choice =
    isUnowned === 'false'
      ? { ...everything, hidesUnowned: true }
      : { ...everything, kind: 'nobody' as const };
  return { choice, names: ['owner__isnull'] };
}

export function writeSharing({ kind, users, hidesUnowned }: SharingChoice): Filters {
  const hidden: Filters = hidesUnowned && canHide({ kind }) ? { owner__isnull: '0' } : {};
  const [first] = users;
  if (kind === 'nobody') return { owner__isnull: '1' };
  if (kind === 'all' || first === undefined) return hidden;
  if (kind === 'shared-by') return { shared_by__id: users.join() };
  if (kind === 'not-of') return { owner__id__none: users.join(), ...hidden };
  return users.length === 1 ? { owner__id: String(first) } : { owner__id__in: users.join() };
}

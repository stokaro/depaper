/** One change of many documents: the body of its request, and the sentences that name it. */

import type { Counts, CustomValue } from '../../api/client.ts';
import type { components } from '../../api/schema.ts';
import { type Sharing, writeSharing } from '../../parts/sharing.ts';
import type { SharingWay } from '../../parts/sharing-dialog.tsx';
import type { MessageId, Translate } from '../../text/catalog.ts';
import type { Names } from '../names.ts';
import {
  type NewValue,
  noSteps,
  type Share,
  type Step,
  type Steps,
  shareOf,
  stepOfTag,
  withStep,
} from './plan.ts';

/** The menus with entries of which a document has only one. */
export type OneOfKind = 'correspondent' | 'document_type' | 'storage_path';
export type BulkMenuName = 'tag' | OneOfKind | 'field';

export const kinds = {
  tag: { name: 'title-tags', right: 'view_tag', counts: 'selected_tags' },
  correspondent: {
    name: 'column-correspondent',
    right: 'view_correspondent',
    counts: 'selected_correspondents',
  },
  document_type: { name: 'field-type', right: 'view_documenttype', counts: 'selected_document_types' },
  storage_path: { name: 'column-path', right: 'view_storagepath', counts: 'selected_storage_paths' },
  field: { name: 'title-custom-fields', right: 'view_customfield', counts: 'selected_custom_fields' },
} as const satisfies Record<BulkMenuName, { name: MessageId; right: string; counts: keyof Counts }>;

/** What the user has chosen in the open menu. `steps` is for tags and fields, and `value` for the others. */
export interface Plan {
  steps: Steps;
  value: NewValue;
}

export const noPlan: Plan = { steps: noSteps, value: undefined };
export const isEmptyPlan = ({ steps, value }: Plan): boolean => !steps.size && value === undefined;

export type Change =
  | { kind: 'tag'; steps: Steps }
  | { kind: OneOfKind; value: number | null }
  | { kind: 'field'; added: ReadonlyMap<number, CustomValue>; removed: readonly number[] }
  | { kind: 'access'; way: SharingWay; sharing: Sharing };

type Body = components['schemas']['BulkEditDocumentsRequest'];

/** The names of the reference for a change. */
export function bodyOf(change: Change): Pick<Body, 'method' | 'parameters'> {
  switch (change.kind) {
    case 'tag': {
      const { steps } = change;
      const parameters = { add_tags: withStep(steps, 'add'), remove_tags: withStep(steps, 'remove') };
      return { method: 'modify_tags', parameters };
    }
    case 'field': {
      const add_custom_fields = Object.fromEntries(change.added);
      const parameters = { add_custom_fields, remove_custom_fields: [...change.removed] };
      return { method: 'modify_custom_fields', parameters };
    }
    case 'access': {
      const { owner, ...lists } = writeSharing(change.sharing);
      const merge = change.way === 'merge';
      // Together with the present access, an empty owner changes nothing.
      return {
        method: 'set_permissions',
        parameters: { ...lists, ...(!(merge && owner === null) && { owner: owner ?? null }), merge },
      };
    }
    default:
      return { method: `set_${change.kind}`, parameters: { [change.kind]: change.value } };
  }
}

type Items = ReadonlyMap<number, { id: number; name: string }> | null | undefined;

/** Every tag that this plan changes, also because of another one. */
export function changedTags(
  steps: Steps,
  step: Step,
  tags: NonNullable<Names['tag']>,
  shareIn: (id: number) => Share,
): number[] {
  return [...tags.keys()].filter((id) => stepOfTag(steps, id, shareIn(id), tags) === step);
}

/** How many of the selected documents have an entry. */
export function sharesOf(kind: BulkMenuName, counts: Counts | undefined, selected: number) {
  const known = new Map(
    (counts?.[kinds[kind].counts] ?? []).map(({ id, document_count }) => [id, document_count]),
  );
  return { counts: known, shareIn: (id: number) => shareOf(known.get(id), selected) };
}

/** Says what will happen, one sentence for each kind of change. */
export function linesOf(
  kind: BulkMenuName,
  { steps, value }: Plan,
  items: Items,
  shareIn: (id: number) => Share,
  { text, formats }: { text: Translate; formats: string[] },
): string[] {
  const { compare } = new Intl.Collator(formats, { numeric: true });
  const nameOf = (id: number) => items?.get(id)?.name ?? text('gone-or-private', { id: String(id) });
  const list = (ids: readonly number[]) => ids.map(nameOf).toSorted(compare).join(', ');
  const line = (id: 'bulk-tags-added' | 'bulk-tags-removed' | 'bulk-fields-removed', ids: number[]) =>
    ids.length ? [text(id, { names: list(ids), count: ids.length })] : [];
  if (kind === 'tag') {
    const tags = (items ?? new Map()) as NonNullable<Names['tag']>;
    return [
      ...line('bulk-tags-added', changedTags(steps, 'add', tags, shareIn)),
      ...line('bulk-tags-removed', changedTags(steps, 'remove', tags, shareIn)),
    ];
  }
  if (kind === 'field') return line('bulk-fields-removed', withStep(steps, 'remove'));
  if (value === undefined) return [];
  const field = text(kinds[kind].name);
  return [
    value === null
      ? text('bulk-value-none', { field })
      : text('bulk-value-new', { field, name: nameOf(value) }),
  ];
}

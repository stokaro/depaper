/** One change of many documents: the body of its request, and the sentences that name it. */

import type { Counts, CustomValue } from '../../api/client.ts';
import type { components } from '../../api/schema.ts';
import { type Sharing, writeSharing } from '../../parts/sharing.ts';
import type { SharingWay } from '../../parts/sharing-dialog.tsx';
import { type InTree, isBelow, type Known, tagsBelow, withTag } from '../../parts/tag-tree.ts';
import type { MessageId, Translate } from '../../text/catalog.ts';
import type { Names } from '../names.ts';
import { type NewValue, noSteps, type Step, type Steps, shareOf, stepOfTag, withStep } from './plan.ts';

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
  | { kind: 'tag'; steps: Steps; removed: number[] }
  | { kind: OneOfKind; value: number | null }
  | { kind: 'field'; added: ReadonlyMap<number, CustomValue>; removed: readonly number[] }
  | { kind: 'access'; way: SharingWay; sharing: Sharing };

type Body = components['schemas']['BulkEditDocumentsRequest'];

/** The names of the reference for a change. */
export function bodyOf(change: Change): Pick<Body, 'method' | 'parameters'> {
  switch (change.kind) {
    case 'tag': {
      const { steps } = change;
      const remove_tags = withStep(steps, 'remove');
      const parameters = {
        add_tags: withStep(steps, 'add'),
        remove_tags,
        ...(remove_tags.length > 0 && { expected_removed_tags: change.removed }),
      };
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

/** How many of the selected documents have an entry. */
export function sharesOf(kind: BulkMenuName, counts: Counts | undefined, selected: number) {
  const known = new Map(
    (counts?.[kinds[kind].counts] ?? []).map(({ id, document_count }) => [id, document_count]),
  );
  return { counts: known, shareIn: (id: number) => shareOf(known.get(id), selected) };
}

type Items = ReadonlyMap<number, { id: number; name: string }>;

/** What a plan does with the selected documents as they are now. There is always something. */
export type Effect =
  /**
   * `added` and `removed` have the related tags too, and `steps` only what the user has clicked. `below` has the
   * other tags below a removed one. No document has them now, but one can get them before the server begins.
   */
  | { kind: 'tag'; steps: Steps; added: number[]; removed: number[]; below: number[] }
  | { kind: OneOfKind; value: number | null }
  | { kind: 'field'; added: number[]; removed: number[] };

/**
 * Nothing means that the plan changes none of the documents, for example because somebody else was faster. The
 * request and the sentences of the question both come from the result, so nobody confirms something that the
 * question does not say.
 */
export function effectOf(
  kind: BulkMenuName,
  { steps, value }: Plan,
  items: Items,
  counts: Counts,
  selected: number,
): Effect | undefined {
  const { shareIn } = sharesOf(kind, counts, selected);
  if (kind === 'tag') {
    const tags = items as NonNullable<Names['tag']>;
    // A tag that the user has just created is perhaps not in the list yet.
    const ids = [...new Set([...tags.keys(), ...steps.keys()])];
    const changed = (some: Steps, step: Step) =>
      ids.filter((id) => stepOfTag(some, id, shareIn(id), tags) === step);
    const has = (some: Steps) => changed(some, 'add').length + changed(some, 'remove').length > 0;
    const left = new Map([...steps].filter((one) => has(new Map([one]))));
    if (!left.size) return undefined;
    const removed = changed(left, 'remove');
    const parents = withStep(left, 'remove');
    const isOther = (id: number) =>
      !removed.includes(id) && parents.some((parent) => isBelow(id, parent, tags));
    return { kind, steps: left, added: changed(left, 'add'), removed, below: ids.filter(isOther) };
  }
  if (kind === 'field') {
    const added = withStep(steps, 'add');
    const removed = withStep(steps, 'remove').filter((id) => shareIn(id) !== 'none');
    return added.length || removed.length ? { kind, added, removed } : undefined;
  }
  // Documents can have a value that this user does not see. So taking values away always counts as a change.
  if (value === undefined || (value !== null && shareIn(value) === 'all')) return undefined;
  return { kind, value };
}

/** Everything that the clicked tags bring or take away, whether a document has it or not. */
const relatedTags = (steps: Steps, tags: Known<InTree>) =>
  new Set(
    [...steps].flatMap(([id, step]) =>
      (step === 'add' ? withTag([], id, tags) : [id, ...tagsBelow(id, tags)]).map((one) => `${step} ${one}`),
    ),
  );

/** Whether these clicks now mean something else than with the tree that the user has seen. */
export function hasOtherTags(steps: Steps, seen: Known<InTree>, now: Known<InTree>): boolean {
  const [before, after] = [relatedTags(steps, seen), relatedTags(steps, now)];
  return before.size !== after.size || [...after].some((one) => !before.has(one));
}

/** A question with more names would push its buttons out of the window. */
export const mostNames = 10;

/**
 * Says what will happen, one sentence for each kind of change. Only a superuser sees every tag for sure. After
 * `most` names, a sentence has only the number of the others.
 */
export function linesOf(
  effect: Effect,
  items: Items,
  {
    text,
    formats,
    seesAll,
    most = Number.POSITIVE_INFINITY,
  }: { text: Translate; formats: string[]; seesAll: boolean; most?: number },
): string[] {
  const { compare } = new Intl.Collator(formats, { numeric: true });
  const nameOf = (id: number) => items.get(id)?.name ?? text('gone-or-private', { id: String(id) });
  const isClicked = (id: number) => effect.kind === 'tag' && effect.steps.has(id);
  const list = (ids: readonly number[]) => {
    const sorted = ids.toSorted((one, other) => compare(nameOf(one), nameOf(other)));
    if (ids.length <= most) return sorted.map(nameOf).join(', ');
    // What the user has clicked comes first.
    const first = [...sorted.filter(isClicked), ...sorted.filter((id) => !isClicked(id))].slice(0, most);
    const names = sorted.filter((id) => first.includes(id)).map(nameOf);
    return text('names-and-more', { names: names.join(', '), count: ids.length - most });
  };
  const line = (
    id: 'bulk-tags-added' | 'bulk-tags-removed' | 'bulk-tags-below' | 'bulk-fields-removed',
    ids: number[],
  ) => (ids.length ? [text(id, { names: list(ids), count: ids.length })] : []);
  if (effect.kind === 'tag')
    return [
      ...line('bulk-tags-added', effect.added),
      ...line('bulk-tags-removed', effect.removed),
      ...line('bulk-tags-below', effect.below),
      ...(effect.removed.length && !seesAll ? [text('bulk-tags-below-private')] : []),
    ];
  // The dialog for the values names the added fields.
  if (effect.kind === 'field') return line('bulk-fields-removed', effect.removed);
  const { value } = effect;
  const field = text(kinds[effect.kind].name);
  return [
    value === null
      ? text('bulk-value-none', { field })
      : text('bulk-value-new', { field, name: nameOf(value) }),
  ];
}

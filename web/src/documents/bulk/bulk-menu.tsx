import { useQuery } from '@tanstack/react-query';
import type { RefObject } from 'react';
import type { Counts } from '../../api/client.ts';
import { customFieldsQuery, tagsQuery } from '../../api/queries.ts';
import { ActionButton } from '../../parts/button.tsx';
import { simple } from '../../parts/match.ts';
import { Failure, Message } from '../../parts/message.tsx';
import { useLanguage } from '../../text/language.tsx';
import { type EntryItems, EntryList, type EntryNote } from '../filters/entry-list.tsx';
import { EntryPopover } from '../filters/entry-popover.tsx';
import type { Names } from '../names.ts';
import { type BulkMenuName, isEmptyPlan, kinds, noPlan, type Plan, sharesOf } from './change.ts';
import { clickField, clickTag, clickValue, type Step, stepOfTag, stepOfValue } from './plan.ts';

/** The entries of each menu. Undefined while they load. */
export function useItems(kind: BulkMenuName | undefined, names: Names): EntryItems {
  const { data: fields } = useQuery({ ...customFieldsQuery, enabled: kind === 'field' });
  // Each opening asks for the present tree. No message says that somebody has moved a tag.
  useQuery({ ...tagsQuery, enabled: kind === 'tag', staleTime: 0 });
  if (kind === undefined) return undefined;
  return (kind === 'field' ? fields : names[kind]) ?? undefined;
}

const emptyNames = {
  correspondent: 'filter-no-correspondent',
  document_type: 'filter-no-type',
  storage_path: 'filter-no-path',
} as const;

const notes = { add: 'bulk-note-add', remove: 'bulk-note-remove' } as const;

/** What happens to an entry of the menu when the user applies the plan. */
function stepOf(
  kind: BulkMenuName,
  plan: Plan,
  id: number,
  items: EntryItems,
  shares: Shares,
): Step | undefined {
  const share = shares.shareIn(id);
  if (kind === 'tag') return stepOfTag(plan.steps, id, share, (items ?? new Map()) as TagItems);
  if (kind === 'field') return plan.steps.get(id);
  return stepOfValue(plan.value, id, share);
}

type Shares = ReturnType<typeof sharesOf>;
type TagItems = NonNullable<Names['tag']>;

export interface BulkMenuProps {
  kind: BulkMenuName;
  /** The button that has opened the menu. */
  trigger: RefObject<HTMLElement | null>;
  isOpen: boolean;
  onClose: () => void;
  items: EntryItems;
  /** The state of the selected documents. Undefined while it loads. */
  counts: Counts | undefined;
  selected: number;
  failure: { error: unknown; again: () => void } | undefined;
  /** The user wants to apply the plan, and the state of the documents is still on its way. */
  isWaiting: boolean;
  plan: Plan;
  onPlan: (plan: Plan) => void;
  onApply: () => void;
  /** Opens the dialog for a new entry. Without it, the user may not add one. */
  onCreate: ((name: string) => void) | undefined;
}

/**
 * The entries of the selected documents, and what the user wants to change. The server hears nothing of it
 * until the user applies the plan.
 */
export function BulkMenu(props: BulkMenuProps) {
  const { kind, trigger, isOpen, onClose } = props;
  const { text } = useLanguage();
  return (
    <EntryPopover
      label={text('bulk-menu', { name: text(kinds[kind].name) })}
      triggerRef={trigger}
      isOpen={isOpen}
      onOpenChange={(next) => !next && onClose()}
    >
      <Entries {...props} />
    </EntryPopover>
  );
}

function Entries({
  kind,
  items,
  counts,
  selected,
  failure,
  isWaiting,
  plan,
  onPlan,
  onApply,
  onCreate,
}: BulkMenuProps) {
  const { text } = useLanguage();
  const shares = sharesOf(kind, counts, selected);
  const { shareIn } = shares;
  const step = (id: number) => stepOf(kind, plan, id, items, shares);
  const isList = kind === 'tag' || kind === 'field';
  const toggle = (id: number | null) => {
    if (!isList)
      return onPlan({ ...plan, value: clickValue(plan.value, id, id === null ? 'none' : shareIn(id)) });
    if (id === null) return;
    const steps =
      kind === 'tag'
        ? clickTag(plan.steps, id, shareIn(id), (items ?? new Map()) as TagItems)
        : clickField(plan.steps, id, shareIn(id));
    onPlan({ ...plan, steps });
  };
  const noteOf = (id: number | null): EntryNote | undefined => {
    if (id === null) return undefined;
    const next = step(id);
    if (!next) return undefined;
    const isNewValue = kind === 'field' && next === 'add' && shareIn(id) !== 'none';
    return { kind: next, text: text(isNewValue ? 'bulk-note-value' : notes[next]) };
  };
  const isNew = (typed: string) =>
    !!typed && !!items && ![...items.values()].some(({ name }) => simple(name) === simple(typed));
  return (
    <EntryList
      label={text(kinds[kind].name)}
      items={counts && items}
      hasFailed={failure !== undefined}
      counts={shares.counts}
      stateOf={(id) => {
        const next = step(id);
        if (next) return next === 'add' ? 'chosen' : 'free';
        const share = shareIn(id);
        return share === 'all' ? 'chosen' : share === 'some' ? 'some' : 'free';
      }}
      noteOf={noteOf}
      chosen={[...shares.counts].flatMap(([id, count]) => (count > 0 ? [id] : []))}
      empty={
        isList ? undefined : { label: text(emptyNames[kind]), state: plan.value === null ? 'chosen' : 'free' }
      }
      onToggle={toggle}
      end={(typed) => (
        <>
          {/* Without the present state, nobody can say what the plan does. */}
          <ActionButton
            main
            isDisabled={isEmptyPlan(plan) || !counts || !items || failure !== undefined}
            onPress={onApply}
          >
            {text('bulk-apply')}
          </ActionButton>
          <ActionButton isDisabled={isEmptyPlan(plan)} onPress={() => onPlan(noPlan)}>
            {text('bulk-reset')}
          </ActionButton>
          {onCreate && isNew(typed) && (
            <ActionButton onPress={() => onCreate(typed)}>
              {text('create-name', { name: typed })}
            </ActionButton>
          )}
        </>
      )}
    >
      {failure && (
        <Failure error={failure.error} onRetry={failure.again}>
          <p>{text('bulk-uncounted')}</p>
        </Failure>
      )}
      {isWaiting && <Message kind="info">{text('bulk-counting')}</Message>}
    </EntryList>
  );
}

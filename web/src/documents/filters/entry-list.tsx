import { type ReactNode, type RefObject, useMemo, useState } from 'react';
import {
  Autocomplete,
  Dialog,
  Input,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  SearchField,
  Virtualizer,
} from 'react-aria-components';
import { MinusIcon } from '../../parts/icons.tsx';
import { hasMouse } from '../../parts/media.ts';
import { useLanguage } from '../../text/language.tsx';
import { type Entry, findEntries, onlyEntry, sortEntries } from './entries.ts';
import styles from './entry-list.module.css';

/** `some` is for an entry that only some of the selected documents have. */
export type EntryState = 'chosen' | 'some' | 'excluded' | 'free';

/** What happens to an entry when the user applies the choice. */
export interface EntryNote {
  kind: 'add' | 'remove';
  text: string;
}

export type EntryItems =
  ReadonlyMap<number, { id: number; name: string; color?: string; parent?: number | null }> | undefined;

export interface EntryListProps {
  /** What the entries are, for example `text('title-tags')`. */
  label: string;
  /** Undefined while the names load. */
  items: EntryItems;
  /** Something did not load, and `children` says what. */
  hasFailed?: boolean;
  /** Documents for each entry. Undefined while they load. */
  counts: ReadonlyMap<number, number> | undefined;
  stateOf: (id: number) => EntryState;
  noteOf?: ((id: number | null) => EntryNote | undefined) | undefined;
  /** The entries at the top. One without a name is gone or private, and has a row all the same. */
  chosen: number[];
  /** The entry for documents without a value. */
  empty?: { label: string; state: EntryState; isDisabled?: boolean } | undefined;
  /** Null is the entry for documents without a value. */
  onToggle: (id: number | null) => void;
  /** The user has picked the only match with Enter. Without this, the search is empty again for the next one. */
  onPicked?: (() => void) | undefined;
  /** Switches that belong to the choice. */
  children?: ReactNode;
  /** Buttons below the list. They get what the user has typed. */
  end?: ((typed: string) => ReactNode) | undefined;
}

/** The first entry has no object. */
const emptyKey = 'empty';

/** A list with a search at its top. The user chooses entries with the pointer, the arrows, or Enter. */
export function EntryList({
  label,
  items,
  hasFailed = false,
  counts,
  stateOf,
  noteOf,
  chosen,
  empty,
  onToggle,
  onPicked,
  children,
  end,
}: EntryListProps) {
  const { text, formats } = useLanguage();
  const [typed, setTyped] = useState('');
  // The order stays while the list is open. An entry must not run away from the pointer.
  const [order, setOrder] = useState<{ chosen: Set<number>; counts: typeof counts }>();
  if (!order && items) setOrder({ chosen: new Set(chosen), counts });
  const known = items ?? new Map();
  const gone = chosen.filter((id) => items && !known.has(id));
  const entries = useMemo(
    () =>
      sortEntries(
        (items ?? new Map()).values(),
        order?.counts ?? new Map(),
        order?.chosen ?? new Set(),
        formats,
      ),
    [items, order, formats],
  );
  const found = findEntries(entries, typed);
  const rows = [
    ...(typed.trim() || !items
      ? []
      : [
          ...(empty ? [{ key: emptyKey, entry: undefined, label: empty.label }] : []),
          ...gone.map((id) => ({
            key: String(id),
            entry: undefined,
            label: text('gone-or-private', { id: String(id) }),
          })),
        ]),
    ...found.map((entry) => ({ key: String(entry.id), entry, label: entry.name })),
  ];
  const idOf = (key: string) => (key === emptyKey ? null : Number(key));
  const stateOfKey = (key: string) => (key === emptyKey ? (empty?.state ?? 'free') : stateOf(Number(key)));
  const selected = rows
    .filter(({ key }) => ['chosen', 'excluded'].includes(stateOfKey(key)))
    .map(({ key }) => key);
  return (
    <>
      {/* Enter picks an entry only if it is clear which one, so nothing is marked before the user presses an arrow. */}
      <Autocomplete inputValue={typed} onInputChange={setTyped} disableAutoFocusFirst>
        <SearchField
          aria-label={text('search-in', { name: label })}
          autoFocus={hasMouse()}
          className={styles.search ?? ''}
          onKeyDown={(event) => {
            const only = onlyEntry(found, typed);
            const isMarked = (event.target as Element).getAttribute('aria-activedescendant');
            if (event.key !== 'Enter' || !only || isMarked) return;
            event.preventDefault();
            onToggle(only.id);
            if (onPicked) onPicked();
            else setTyped('');
          }}
        >
          <Input placeholder={text('search-in', { name: label })} />
        </SearchField>
        {children}
        <Virtualizer layout={ListLayout} layoutOptions={{ estimatedRowHeight: 32, padding: 4 }}>
          <ListBox
            aria-label={label}
            className={styles.list ?? ''}
            items={rows}
            dependencies={[rows, stateOf, noteOf, counts]}
            selectionMode="multiple"
            // Escape closes the menu. Without this, it would also take the choice away.
            escapeKeyBehavior="none"
            selectedKeys={selected}
            disabledKeys={empty?.isDisabled ? [emptyKey] : []}
            onSelectionChange={(keys) => {
              const now = keys === 'all' ? new Set(rows.map(({ key }) => key)) : keys;
              const changed = rows.find(({ key }) => now.has(key) !== selected.includes(key));
              if (changed) onToggle(idOf(changed.key));
            }}
            // React Aria makes an option of it, and an option without a text has no name for a screen reader.
            {...((items || !hasFailed) && {
              renderEmptyState: () => (
                <p className={styles.nothing}>{text(items ? 'no-match' : 'loading')}</p>
              ),
            })}
          >
            {(row) => (
              <Row
                {...row}
                id={row.key}
                state={stateOfKey(row.key)}
                note={noteOf?.(idOf(row.key))}
                counts={counts}
                isFlat={!!typed.trim()}
              />
            )}
          </ListBox>
        </Virtualizer>
      </Autocomplete>
      {end && <div className={styles.end}>{end(typed.trim())}</div>}
    </>
  );
}

function Row({
  id,
  entry,
  label,
  state,
  note,
  counts,
  isFlat,
}: {
  id: string;
  entry: Entry | undefined;
  label: string;
  state: EntryState;
  note: EntryNote | undefined;
  counts: ReadonlyMap<number, number> | undefined;
  isFlat: boolean;
}) {
  const { text } = useLanguage();
  const count = entry && (counts ? (counts.get(entry.id) ?? 0) : undefined);
  const depth = isFlat ? 0 : (entry?.above.length ?? 0);
  return (
    <ListBoxItem
      id={id}
      textValue={label}
      className={`${styles.entry} ${styles[state]} ${count === 0 && state === 'free' ? styles.weak : ''}`}
      style={{ paddingInlineStart: `${0.5 + Math.min(depth, 5)}rem` }}
    >
      <span className={styles.mark} aria-hidden="true">
        {state === 'chosen' && '✓'}
        {(state === 'excluded' || state === 'some') && <MinusIcon />}
      </span>
      {entry?.color && <span className={styles.swatch} style={{ backgroundColor: entry.color }} />}
      <span className={styles.name} dir="auto">
        {isFlat && entry && entry.above.length > 0 && (
          <span className={styles.above}>{`${entry.above.join(' › ')} › `}</span>
        )}
        {label}
      </span>
      {state === 'excluded' && <span className={styles.unseen}>{text('excluded')}</span>}
      {state === 'some' && <span className={styles.unseen}>{text('entry-in-some')}</span>}
      {note && (
        <span className={styles.note} data-kind={note.kind}>
          {note.text}
        </span>
      )}
      {count !== undefined && <span className={styles.count}>{count}</span>}
    </ListBoxItem>
  );
}

/** The window above the page for such a list. Without a trigger, it belongs to the `DialogTrigger` around it. */
export function EntryPopover({
  label,
  children,
  ...props
}: {
  label: string;
  children: ReactNode;
  triggerRef?: RefObject<Element | null>;
  isOpen?: boolean;
  onOpenChange?: (isOpen: boolean) => void;
}) {
  return (
    <Popover {...props} className={styles.popover ?? ''} placement="bottom start">
      <Dialog aria-label={label} className={styles.dialog ?? ''}>
        {children}
      </Dialog>
    </Popover>
  );
}

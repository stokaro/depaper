import { type ReactNode, useMemo, useState } from 'react';
import {
  Autocomplete,
  Button,
  Dialog,
  DialogTrigger,
  Input,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  SearchField,
  Virtualizer,
} from 'react-aria-components';
import { IconButton } from '../../parts/button.tsx';
import { CrossIcon, DownIcon, MinusIcon } from '../../parts/icons.tsx';
import { hasMouse } from '../../parts/media.ts';
import { useLanguage } from '../../text/language.tsx';
import styles from './choice-menu.module.css';
import { type Entry, findEntries, onlyEntry, sortEntries } from './entries.ts';

type State = 'chosen' | 'excluded' | 'free';

export interface ChoiceMenuProps {
  /** What the menu filters by, for example `text('title-tags')`. */
  label: string;
  /** Undefined while the names load. */
  items:
    | ReadonlyMap<number, { id: number; name: string; color?: string; parent?: number | null }>
    | undefined;
  /** Documents of the present list for each entry. Undefined while the list loads. */
  counts: ReadonlyMap<number, number> | undefined;
  stateOf: (id: number) => State;
  /** The chosen and the excluded entries, also those that are gone or private. */
  chosen: number[];
  /** The entry for documents without a value. */
  empty: { label: string; state: State; isDisabled?: boolean };
  /** Null is the entry for documents without a value. */
  onToggle: (id: number | null) => void;
  onClear: () => void;
  /** What the button says instead of a number, for example "Any value". */
  summary?: string | undefined;
  /** Switches that belong to the choice. */
  children?: ReactNode;
}

/** The first entry has no object. */
const emptyKey = 'empty';

function Entries({
  items,
  counts,
  stateOf,
  chosen,
  empty,
  onToggle,
  onClose,
  label,
  children,
}: ChoiceMenuProps & { onClose: () => void }) {
  const { text, formats } = useLanguage();
  const [typed, setTyped] = useState('');
  // The order stays while the menu is open. An entry must not run away from the pointer.
  const [order] = useState(() => ({ chosen: new Set(chosen), counts }));
  const known = items ?? new Map();
  const gone = chosen.filter((id) => items && !known.has(id));
  const entries = useMemo(
    () => sortEntries((items ?? new Map()).values(), order.counts ?? new Map(), order.chosen, formats),
    [items, order, formats],
  );
  const found = findEntries(entries, typed);
  const rows = [
    ...(typed.trim()
      ? []
      : [
          { key: emptyKey, entry: undefined, label: empty.label },
          ...gone.map((id) => ({
            key: String(id),
            entry: undefined,
            label: text('gone-or-private', { id: String(id) }),
          })),
        ]),
    ...found.map((entry) => ({ key: String(entry.id), entry, label: entry.name })),
  ];
  const stateOfKey = (key: string) => (key === emptyKey ? empty.state : stateOf(Number(key)));
  const selected = rows.filter(({ key }) => stateOfKey(key) !== 'free').map(({ key }) => key);
  const toggle = (key: string) => onToggle(key === emptyKey ? null : Number(key));
  return (
    // Enter picks an entry only if it is clear which one, so nothing is marked before the user presses an arrow.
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
          onClose();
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
          dependencies={[rows, selected.join(), counts]}
          selectionMode="multiple"
          // Escape closes the menu. Without this, it would also take the choice away.
          escapeKeyBehavior="none"
          selectedKeys={selected}
          disabledKeys={empty.isDisabled ? [emptyKey] : []}
          onSelectionChange={(keys) => {
            const now = keys === 'all' ? new Set(rows.map(({ key }) => key)) : keys;
            const changed = rows.find(({ key }) => now.has(key) !== selected.includes(key));
            if (changed) toggle(changed.key);
          }}
          renderEmptyState={() => (
            <p className={styles.nothing}>{items ? text('no-match') : text('loading')}</p>
          )}
        >
          {(row) => (
            <Row {...row} id={row.key} state={stateOfKey(row.key)} counts={counts} isFlat={!!typed.trim()} />
          )}
        </ListBox>
      </Virtualizer>
    </Autocomplete>
  );
}

function Row({
  id,
  entry,
  label,
  state,
  counts,
  isFlat,
}: {
  id: string;
  entry: Entry | undefined;
  label: string;
  state: State;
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
        {state === 'excluded' && <MinusIcon />}
      </span>
      {entry?.color && <span className={styles.swatch} style={{ backgroundColor: entry.color }} />}
      <span className={styles.name} dir="auto">
        {isFlat && entry && entry.above.length > 0 && (
          <span className={styles.above}>{`${entry.above.join(' › ')} › `}</span>
        )}
        {label}
      </span>
      {state === 'excluded' && <span className={styles.unseen}>{text('excluded')}</span>}
      {count !== undefined && <span className={styles.count}>{count}</span>}
    </ListBoxItem>
  );
}

/** A button that opens a list to choose from. The button says what is chosen. */
export function ChoiceMenu({
  isOpen,
  onOpenChange,
  ...props
}: ChoiceMenuProps & { isOpen: boolean; onOpenChange: (isOpen: boolean) => void }) {
  const { text } = useLanguage();
  const { label, items, chosen, empty, summary, onClear } = props;
  const isActive = chosen.length > 0 || empty.state !== 'free';
  const [first] = chosen;
  const name = chosen.length === 1 && first !== undefined ? items?.get(first)?.name : undefined;
  const says = summary ?? name ?? (chosen.length ? String(chosen.length) : undefined);
  return (
    <div className={styles.menu} data-active={isActive || undefined}>
      <DialogTrigger isOpen={isOpen} onOpenChange={onOpenChange}>
        <Button className={styles.button ?? ''}>
          <span>{label}</span>
          {isActive && says && (
            <span className={styles.says} dir="auto">
              {says}
            </span>
          )}
          <DownIcon />
        </Button>
        <Popover className={styles.popover ?? ''} placement="bottom start">
          <Dialog aria-label={text('filter-of', { name: label })} className={styles.dialog ?? ''}>
            <Entries {...props} onClose={() => onOpenChange(false)} />
          </Dialog>
        </Popover>
      </DialogTrigger>
      {isActive && (
        <IconButton label={text('remove-filter', { name: label })} icon={<CrossIcon />} onPress={onClear} />
      )}
    </div>
  );
}

/** Turns the meaning of a choice around. */
export function ChoiceSwitch<Value extends string>({
  label,
  value,
  values,
  onChange,
}: {
  label: string;
  value: Value;
  values: readonly { id: Value; label: string }[];
  onChange: (value: Value) => void;
}) {
  return (
    <fieldset className={styles.switch}>
      <legend className={styles.unseen}>{label}</legend>
      {values.map((one) => (
        <label key={one.id}>
          <input type="radio" name={label} checked={one.id === value} onChange={() => onChange(one.id)} />
          {one.label}
        </label>
      ))}
    </fieldset>
  );
}

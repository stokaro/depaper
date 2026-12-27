import {
  type KeyboardEvent,
  type ReactNode,
  useContext,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import {
  Button,
  ComboBox,
  ComboBoxStateContext,
  Input,
  Label,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  Virtualizer,
} from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { HiddenQuestion } from './hidden-question.tsx';
import { CrossIcon, DownIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';
import { hasWords, named } from './match.ts';

/** Something with a name that a user can choose. */
export interface Choice<Id extends string | number = number> {
  id: Id;
  name: string;
}

/** The text of a user that is no choice yet. The form keeps it, so that it does not disappear without a word. */
export interface Typed {
  text: string;
  /** The user has gone on to something else. */
  isLeft: boolean;
  /** The user has pressed Enter before the list was there. A part of a name is then enough when it arrives. */
  isEntered?: boolean;
}

export interface ChoiceProps<Value, Item extends Choice<string | number>> extends FieldProps<Value> {
  /** Nothing while the names still load. */
  items: Item[] | undefined;
  typed: Typed | undefined;
  onTyped: (typed: Typed | undefined) => void;
}

/** Whether the user waits for an entry that does not exist, so that the form can offer to create it. */
export const isMissing = (
  items: Choice<string | number>[] | undefined,
  typed: Typed | undefined,
): typed is Typed => !!typed?.isLeft && !!items && named(items, typed.text).length === 0;

const ownName = ({ name }: Choice<string | number>): string => name;

/**
 * Whether the list can come. React Aria closes it as soon as the page around the field scrolls, and a tap on a field
 * at the edge scrolls the page. So the list waits for the next frame, when the page has heard about that.
 */
function useOpenList() {
  const state = useContext(ComboBoxStateContext);
  const isOpen = !!state?.isOpen;
  const [isSettled, setSettled] = useState(false);
  useEffect(() => {
    if (!isOpen) return;
    const frame = requestAnimationFrame(() => setSettled(true));
    return () => {
      cancelAnimationFrame(frame);
      setSettled(false);
    };
  }, [isOpen]);
  return {
    isOpen: isOpen && isSettled,
    onOpenChange: (next: boolean) => {
      if (!next) state?.close();
    },
  };
}

/** Only the visible choices are in the page, because an archive can have thousands of tags. */
export function Choices<Item extends Choice<string | number>>({
  fullName = ownName,
  children = (item) => <bdi>{item.name}</bdi>,
  nothing,
  below,
}: {
  /** What the search looks at. */
  fullName?: ((item: Item) => string) | undefined;
  /** How an entry looks. */
  children?: ((item: Item) => ReactNode) | undefined;
  /** Stands in the place of an empty list. */
  nothing?: string | undefined;
  /** Something about the list, below it. */
  below?: ReactNode;
}) {
  const { text } = useLanguage();
  const list = useOpenList();
  return (
    <Popover {...list} className={`${styles.popover} ${styles.below}`}>
      <Virtualizer layout={ListLayout} layoutOptions={{ estimatedRowHeight: 32, padding: 4 }}>
        <ListBox
          className={styles.choices}
          dependencies={[fullName, children]}
          renderEmptyState={() => (
            // It is no entry, so a press on it leaves the focus in the field.
            <p className={styles.nothing} onPointerDown={(event) => event.preventDefault()}>
              {nothing ?? text('no-match')}
            </p>
          )}
        >
          {(item: Item) => (
            <ListBoxItem className={styles.choice} textValue={fullName(item)}>
              {children(item)}
            </ListBoxItem>
          )}
        </ListBox>
      </Virtualizer>
      {below}
    </Popover>
  );
}

/**
 * Only typing opens the list. After Enter or Tab, an unresolved name can differ from the selected value.
 * Opening the list again then would hide the rest of the dialog from a screen reader.
 */
export const opensWith = (typed: Typed | undefined): 'input' | 'manual' =>
  typed && !typed.isLeft ? 'input' : 'manual';

/** What happens to the typed text with Enter, with Escape, and when the user leaves the field. */
export function useTyped<Id extends string | number, Item extends Choice<Id>>({
  items,
  typed,
  onTyped,
  onTake,
  fullName = ownName,
}: Pick<ChoiceProps<unknown, Item>, 'items' | 'typed' | 'onTyped'> & {
  onTake: (id: Id) => void;
  fullName?: ((item: Item) => string) | undefined;
}) {
  const { text } = useLanguage();
  /** Takes the entry with this name. Enter also takes the only one that the list shows for a part of a name. */
  const settle = (takesPart: boolean) => {
    if (!typed) return;
    if (!typed.text.trim()) return onTyped(undefined);
    if (!items) return onTyped({ ...typed, isLeft: true, isEntered: takesPart || !!typed.isEntered });
    let found = named(items, typed.text);
    if (!found.length && takesPart) found = items.filter((item) => hasWords(fullName(item), typed.text));
    const [only] = found;
    if (only && found.length === 1) {
      onTyped(undefined);
      onTake(only.id);
    } else if (!typed.isLeft || typed.isEntered) onTyped({ text: typed.text, isLeft: true });
  };
  // The names can come later than the text, and somebody can create the missing one.
  const settleLater = useEffectEvent(() => typed?.isLeft && settle(!!typed.isEntered));
  const count = items?.length;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new entry changes the number
  useEffect(() => {
    settleLater();
  }, [count]);

  const reason = () => {
    if (!typed?.isLeft || !items) return undefined;
    const message = named(items, typed.text).length > 1 ? 'name-several' : 'name-missing';
    return <span role="status">{text(message)}</span>;
  };
  return { settle, reason: reason() };
}

export function ChoiceInput({
  isReadOnly,
  typed,
  onTyped,
  settle,
  onBackspace,
  children,
}: {
  isReadOnly: boolean;
  settle: (takesPart: boolean) => void;
  /** The user presses Backspace, and there is no text to delete. */
  onBackspace?: (() => void) | undefined;
  /** Controls in front of the button for the list. */
  children?: ReactNode;
} & Pick<ChoiceProps<unknown, Choice>, 'typed' | 'onTyped'>) {
  const { text } = useLanguage();
  const state = useContext(ComboBoxStateContext);
  const box = useRef<HTMLDivElement>(null);
  const isOpen = !!state?.isOpen;
  // The pending list can open after Tab has already moved focus to the next field.
  useLayoutEffect(() => {
    if (typed?.isLeft && state?.isOpen && !state.isFocused) state.close();
  }, [state, typed?.isLeft]);
  // Some browsers scroll to the field only later, and that would close the list.
  useLayoutEffect(() => {
    if (isOpen) box.current?.scrollIntoView({ block: 'nearest' });
  }, [isOpen]);
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return;
    if (!typed) {
      const isInput = event.target instanceof HTMLInputElement && event.target.value === '';
      // Who holds the key to delete a text must not lose the entries too.
      if (event.key === 'Backspace' && isInput && !event.repeat && !isReadOnly) onBackspace?.();
      return;
    }
    if (event.key === 'Escape') onTyped(undefined);
    if (event.key !== 'Enter') return;
    // This Enter is for the text. The next one saves.
    event.preventDefault();
    const focused = state?.isOpen ? state.selectionManager.focusedKey : null;
    if (focused === null || focused === undefined) settle(true);
    // React Aria says nothing when the user picks what was picked before.
    else if (focused === state?.value) onTyped(undefined);
  };
  return (
    <div ref={box} className={styles.input} onKeyDownCapture={press}>
      <Input />
      {children}
      {!isReadOnly && (
        <Button className={styles.inner} aria-label={text('show-choices')}>
          <DownIcon />
        </Button>
      )}
    </div>
  );
}

/**
 * Picks one entry of a list by typing its name or a part of it. An empty text means no entry. A value that
 * is not in the list, because the user may not see it, stays until the user picks another one or takes it
 * away.
 */
export function ChoiceField<Id extends string | number, Item extends Choice<Id> = Choice<Id>>({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  typed,
  onTyped,
  isReadOnly = false,
  fullName,
  option,
  search,
}: ChoiceProps<Id | null, Item> & {
  /** What the search looks at, if it is more than the name. */
  fullName?: (item: Item) => string;
  /** How an entry of the list looks. */
  option?: (item: Item) => ReactNode;
  /**
   * Something else has searched, and `items` has the result. `isOld` is true until it fits to the text. The
   * result can lack the chosen entry.
   */
  search?: { chosen: Item | undefined; isOld: boolean; nothing: string; below?: ReactNode };
}) {
  const { text } = useLanguage();
  const field = useRef<HTMLDivElement>(null);
  const [asks, setAsks] = useState(false);
  const chosen = search ? search.chosen : items?.find(({ id }) => id === value);
  const { settle, reason } = useTyped<Id, Item>({
    items: search?.isOld ? undefined : items,
    typed,
    onTyped,
    onTake: onChange,
    fullName: search ? undefined : fullName,
  });
  const empty = () => {
    // The button goes away with the value.
    field.current?.querySelector('input')?.focus();
    onTyped(undefined);
    onChange(null);
  };
  return (
    <>
      <ComboBox
        ref={field}
        className={styles.field}
        {...(search ? { items: items ?? [] } : { defaultItems: items ?? [] })}
        defaultFilter={search ? () => true : hasWords}
        value={value}
        // React Aria also repeats the present value, for example when the user leaves the field.
        onChange={(key) => {
          if (key === null || key === value) return;
          onTyped(undefined);
          onChange(key as Id);
        }}
        inputValue={typed?.text ?? chosen?.name ?? ''}
        onInputChange={(next) => {
          const isText = next !== '' && next !== chosen?.name;
          onTyped(isText ? { text: next, isLeft: false } : undefined);
          if (next === '' && chosen) onChange(null);
        }}
        // The list opens for a text of the user, and not when the name of a choice comes into the field.
        menuTrigger={opensWith(typed)}
        onBlur={() => settle(false)}
        isInvalid={!!(error || reason)}
        isReadOnly={isReadOnly}
        allowsEmptyCollection
      >
        <Label className={styles.label}>
          <LabelText>{label}</LabelText>
        </Label>
        <ChoiceInput isReadOnly={isReadOnly} typed={typed} onTyped={onTyped} settle={settle}>
          {!isReadOnly && value !== null && items && (
            // Without the slot, it would be another button for the list.
            <Button
              slot={null}
              className={styles.inner}
              aria-label={text('empty-field', { field: label })}
              onPress={() => (chosen ? empty() : setAsks(true))}
            >
              <CrossIcon />
            </Button>
          )}
        </ChoiceInput>
        <Notes hint={hint} error={error ?? reason} />
        <Choices<Item> fullName={fullName} nothing={search?.nothing} below={search?.below}>
          {option}
        </Choices>
      </ComboBox>
      <HiddenQuestion
        entry={label}
        isOpen={asks}
        onClose={() => setAsks(false)}
        onRemove={() => onChange(null)}
      />
    </>
  );
}

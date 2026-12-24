import { type KeyboardEvent, type ReactNode, useContext, useEffect, useEffectEvent } from 'react';
import {
  Button,
  ComboBox,
  ComboBoxStateContext,
  ComboBoxValue,
  Input,
  Label,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  Tag,
  TagGroup,
  TagList,
  useFilter,
  Virtualizer,
} from 'react-aria-components';
import type { Tag as DocumentTag, Name } from '../api/client.ts';
import { tagColors } from '../preferences/theme.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { CrossIcon, DownIcon } from './icons.tsx';
import { named } from './match.ts';

/** The text of a user that is no choice yet. The form keeps it, so that it does not disappear without a word. */
export interface Typed {
  text: string;
  /** The user has gone on to something else. */
  isLeft: boolean;
}

interface ChoiceProps<Value, Item extends Name> extends FieldProps<Value> {
  /** Nothing while the names still load. */
  items: Item[] | undefined;
  typed: Typed | undefined;
  onTyped: (typed: Typed | undefined) => void;
}

/** Whether the user waits for an entry that does not exist, so that the form can offer to create it. */
export const isMissing = (items: Name[] | undefined, typed: Typed | undefined): typed is Typed =>
  !!typed?.isLeft && !!items && named(items, typed.text).length === 0;

/** Only the visible choices are in the page, because an archive can have thousands of tags. */
function Choices<Item extends Name>({
  children,
}: {
  /** What stands before the name. */
  children?: (item: Item) => ReactNode;
}) {
  const { text } = useLanguage();
  return (
    <Popover className={`${styles.popover} ${styles.below}`}>
      <Virtualizer layout={ListLayout} layoutOptions={{ estimatedRowHeight: 32, padding: 4 }}>
        <ListBox
          className={styles.choices}
          renderEmptyState={() => <p className={styles.nothing}>{text('no-match')}</p>}
        >
          {(item: Item) => (
            <ListBoxItem className={styles.choice} textValue={item.name}>
              {children?.(item)}
              <bdi>{item.name}</bdi>
            </ListBoxItem>
          )}
        </ListBox>
      </Virtualizer>
    </Popover>
  );
}

/** What happens to the typed text with Enter, with Escape, and when the user leaves the field. */
function useTyped<Item extends Name>({
  items,
  typed,
  onTyped,
  onTake,
}: Pick<ChoiceProps<unknown, Item>, 'items' | 'typed' | 'onTyped'> & { onTake: (id: number) => void }) {
  const { text } = useLanguage();
  const { contains } = useFilter({ sensitivity: 'base' });
  /** Takes the entry with this name. Enter also takes the only one that the list shows for a part of a name. */
  const settle = (takesPart: boolean) => {
    if (!typed) return;
    if (!typed.text.trim()) return onTyped(undefined);
    let found = named(items ?? [], typed.text);
    if (!found.length && takesPart) found = (items ?? []).filter(({ name }) => contains(name, typed.text));
    const [only] = found;
    if (only && found.length === 1) {
      onTyped(undefined);
      onTake(only.id);
    } else if (!typed.isLeft) onTyped({ ...typed, isLeft: true });
  };
  // The names can come later than the text, and somebody can create the missing one.
  const settleLater = useEffectEvent(() => typed?.isLeft && settle(false));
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

function ChoiceInput({
  isReadOnly,
  typed,
  onTyped,
  settle,
}: {
  isReadOnly: boolean;
  settle: (takesPart: boolean) => void;
} & Pick<ChoiceProps<unknown, Name>, 'typed' | 'onTyped'>) {
  const { text } = useLanguage();
  const state = useContext(ComboBoxStateContext);
  const press = (event: KeyboardEvent) => {
    if (!typed || event.nativeEvent.isComposing) return;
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
    <div className={styles.input} onKeyDownCapture={press}>
      <Input />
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
 * is not in the list, because the user may not see it, stays until the user picks another one.
 */
export function ChoiceField({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  typed,
  onTyped,
  isReadOnly = false,
}: ChoiceProps<number | null, Name>) {
  const chosen = items?.find(({ id }) => id === value);
  const { settle, reason } = useTyped({ items, typed, onTyped, onTake: onChange });
  return (
    <ComboBox
      className={styles.field}
      defaultItems={items ?? []}
      value={value}
      // React Aria also repeats the present value, for example when the user leaves the field.
      onChange={(key) => {
        if (typeof key !== 'number' || key === value) return;
        onTyped(undefined);
        onChange(key);
      }}
      inputValue={typed?.text ?? chosen?.name ?? ''}
      onInputChange={(next) => {
        const isText = next !== '' && next !== chosen?.name;
        onTyped(isText ? { text: next, isLeft: false } : undefined);
        if (next === '' && chosen) onChange(null);
      }}
      // The list opens for a text of the user, and not when the name of a choice comes into the field.
      menuTrigger={typed ? 'input' : 'manual'}
      onBlur={() => settle(false)}
      isInvalid={!!(error || reason)}
      isReadOnly={isReadOnly}
      allowsEmptyCollection
    >
      <Label className={styles.label}>{label}</Label>
      <ChoiceInput isReadOnly={isReadOnly} typed={typed} onTyped={onTyped} settle={settle} />
      <Notes hint={hint} error={error ?? reason} />
      <Choices />
    </ComboBox>
  );
}

const isSame = (left: number[], right: number[]) =>
  left.length === right.length && left.every((id) => right.includes(id));

/** Picks any number of tags. The chosen ones stand below the field and can be removed there. */
export function TagsField({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  typed,
  onTyped,
  isReadOnly = false,
}: ChoiceProps<number[], DocumentTag>) {
  const { text } = useLanguage();
  const add = (id: number) => value.includes(id) || onChange([...value, id]);
  const { settle, reason } = useTyped({ items, typed, onTyped, onTake: add });
  return (
    <ComboBox
      className={styles.field}
      defaultItems={items ?? []}
      selectionMode="multiple"
      value={value}
      onChange={(keys) => {
        const next = keys.map(Number);
        if (isSame(next, value)) return;
        onTyped(undefined);
        onChange(next);
      }}
      inputValue={typed?.text ?? ''}
      onInputChange={(next) => onTyped(next === '' ? undefined : { text: next, isLeft: false })}
      menuTrigger={typed ? 'input' : 'manual'}
      onBlur={() => settle(false)}
      isInvalid={!!(error || reason)}
      isReadOnly={isReadOnly}
      allowsEmptyCollection
    >
      <Label className={styles.label}>{label}</Label>
      <ChoiceInput isReadOnly={isReadOnly} typed={typed} onTyped={onTyped} settle={settle} />
      <ComboBoxValue<DocumentTag> className={styles.chosen ?? ''}>
        {({ selectedItems }) => (
          <TagGroup
            aria-label={label}
            {...(!isReadOnly && {
              onRemove: (keys) => onChange(value.filter((id) => !keys.has(id))),
            })}
          >
            <TagList
              className={styles.tags}
              // The names of the buttons have a language.
              dependencies={[text]}
              items={selectedItems.filter((item) => item !== null)}
              renderEmptyState={() => <span className={styles.hint}>{text('no-tags')}</span>}
            >
              {(tag) => (
                <Tag className={styles.tag} textValue={tag.name} style={tagColors(tag.color)}>
                  <span className={styles.tagName} dir="auto" title={tag.name}>
                    {tag.name}
                  </span>
                  {!isReadOnly && (
                    <Button slot="remove" aria-label={text('remove')}>
                      <CrossIcon />
                    </Button>
                  )}
                </Tag>
              )}
            </TagList>
          </TagGroup>
        )}
      </ComboBoxValue>
      <Notes hint={hint} error={error ?? reason} />
      <Choices<DocumentTag>>
        {(tag) => <span className={styles.swatch} style={{ backgroundColor: tag.color }} />}
      </Choices>
    </ComboBox>
  );
}

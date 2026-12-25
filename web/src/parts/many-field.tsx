import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { Button, ComboBox, ComboBoxValue, Label, Tag, TagGroup, TagList } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import {
  type Choice,
  ChoiceInput,
  type ChoiceProps,
  Choices,
  opensWith,
  useTyped,
} from './choice-fields.tsx';
import styles from './fields.module.css';
import { Notes } from './fields.tsx';
import { HiddenQuestion } from './hidden-question.tsx';
import { CrossIcon, PrivateIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';
import { hasWords } from './match.ts';

export interface ManyProps<Item extends Choice> extends ChoiceProps<number[], Item> {
  /** The names of the chosen entries, if `items` does not have all of them. Nothing while they load. */
  known?: ReadonlyMap<number, Item> | undefined;
  /** What stands in the place of the entries that the user may not see. They stay when others change. */
  hidden: (count: number) => string;
  /** Says that nothing is chosen. */
  empty: string;
  /** What the search looks at, if it is more than the name. */
  fullName?: (item: Item) => string;
  /** How an entry of the list looks. */
  option?: (item: Item) => ReactNode;
  /** The colors of a chosen entry. */
  colors?: (item: Item) => CSSProperties;
  /** The address of a chosen entry. It opens in a new tab. */
  address?: (item: Item) => string;
  /** The rules for a change, if other entries follow. */
  add?: (value: number[], id: number) => number[];
  remove?: (value: number[], id: number) => number[];
  /** Something else has searched, and `items` has the result. `isOld` is true until it fits to the text. */
  search?: { isOld: boolean; nothing: string; below?: ReactNode };
}

/** The entry for everything that the user may not see. All others have a number. */
const hiddenKey = 'hidden';

/** Picks any number of entries. The chosen ones stand below the field and can be removed there. */
export function ManyField<Item extends Choice>({
  label,
  value,
  onChange,
  error,
  hint,
  items,
  known,
  typed,
  onTyped,
  isReadOnly = false,
  hidden,
  empty,
  fullName,
  option,
  colors,
  address,
  add = (present, id) => [...present, id],
  remove = (present, id) => present.filter((one) => one !== id),
  search,
}: ManyProps<Item>) {
  const { text } = useLanguage();
  const field = useRef<HTMLDivElement>(null);
  const [asks, setAsks] = useState(false);
  const [news, setNews] = useState('');
  const offered = useMemo(() => items && new Map(items.map((item) => [item.id, item])), [items]);
  const names = search ? known : offered;
  const [chosen, unseen, chips] = useMemo(() => {
    const chosen = value.flatMap((id) => names?.get(id) ?? []);
    const unseen = names ? value.filter((id) => !names.has(id)) : [];
    // React Aria draws an entry again when it is another object.
    const chips: { id: number | string; item?: Item }[] = [
      ...chosen.map((item) => ({ id: item.id, item })),
      ...(unseen.length ? [{ id: hiddenKey }] : []),
    ];
    return [chosen, unseen, chips];
  }, [value, names]);

  const take = (id: number) => value.includes(id) || onChange(add(value, id));
  const { settle, reason } = useTyped<number, Item>({
    items: search?.isOld ? undefined : items,
    typed,
    onTyped,
    onTake: take,
    fullName: search ? undefined : fullName,
  });
  const removeAll = (ids: number[]) => ids.reduce(remove, value);
  const removeLast = () => {
    const last = chosen.at(-1);
    if (!last) return;
    const next = removeAll([last.id]);
    onChange(next);
    const gone = chosen.filter(({ id }) => !next.includes(id)).map(({ name }) => name);
    setNews(text('removed', { names: gone.join(', ') }));
  };

  // The entry goes away with the question, so the focus cannot come back to it.
  const [isRemoved, setRemoved] = useState(false);
  useEffect(() => {
    if (!isRemoved) return;
    setRemoved(false);
    field.current?.querySelector('input')?.focus();
  }, [isRemoved]);

  return (
    <>
      <ComboBox
        ref={field}
        className={styles.field}
        {...(search ? { items: items ?? [] } : { defaultItems: items ?? [] })}
        defaultFilter={search ? () => true : hasWords}
        selectionMode="multiple"
        value={value}
        onChange={(keys) => {
          // React Aria knows only the entries of the list. All others stay.
          const added = keys.map(Number).filter((id) => !value.includes(id));
          const removed = value.filter((id) => offered?.has(id) && !keys.includes(id));
          if (!added.length && !removed.length) return;
          onTyped(undefined);
          onChange(added.reduce(add, removeAll(removed)));
        }}
        inputValue={typed?.text ?? ''}
        onInputChange={(next) => onTyped(next === '' ? undefined : { text: next, isLeft: false })}
        menuTrigger={opensWith(typed)}
        onBlur={() => settle(false)}
        isInvalid={!!(error || reason)}
        isReadOnly={isReadOnly}
        allowsEmptyCollection
      >
        <Label className={styles.label}>
          <LabelText>{label}</LabelText>
        </Label>
        <ChoiceInput
          isReadOnly={isReadOnly}
          typed={typed}
          onTyped={onTyped}
          settle={settle}
          onBackspace={removeLast}
        />
        <ComboBoxValue className={styles.chosen ?? ''}>
          {() => (
            <TagGroup
              aria-label={label}
              {...(!isReadOnly && {
                onRemove: (keys) => {
                  if (keys.has(hiddenKey)) setAsks(true);
                  else onChange(removeAll([...keys].map(Number)));
                },
              })}
            >
              <TagList
                className={styles.tags}
                // The names of the buttons have a language.
                dependencies={[text, names, isReadOnly]}
                items={chips}
                renderEmptyState={() => (
                  <span className={styles.hint}>{value.length ? text('loading') : empty}</span>
                )}
              >
                {({ item }) => {
                  const name = item ? item.name : hidden(unseen.length);
                  return (
                    <Tag
                      className={`${styles.tag} ${item ? '' : styles.unseenTag}`}
                      textValue={name}
                      {...(item && colors && { style: colors(item) })}
                      {...(item && address && { href: address(item), target: '_blank' })}
                    >
                      {!item && <PrivateIcon />}
                      <span className={styles.tagName} dir="auto" title={name}>
                        {name}
                      </span>
                      {!isReadOnly && (
                        <Button slot="remove" aria-label={text('remove')}>
                          <CrossIcon />
                        </Button>
                      )}
                    </Tag>
                  );
                }}
              </TagList>
            </TagGroup>
          )}
        </ComboBoxValue>
        <Notes hint={hint} error={error ?? reason} />
        <Choices<Item> fullName={fullName} nothing={search?.nothing} below={search?.below}>
          {option}
        </Choices>
      </ComboBox>
      <span role="status" className={styles.unseen}>
        {news}
      </span>
      <HiddenQuestion
        entry={hidden(unseen.length)}
        isOpen={asks}
        onClose={() => setAsks(false)}
        onRemove={() => {
          onChange(value.filter((id) => !unseen.includes(id)));
          setRemoved(true);
        }}
      />
    </>
  );
}

import { useId, useState } from 'react';
import {
  type DroppableCollectionRootDropEvent,
  isTextDropItem,
  type Key,
  ListBox,
  ListBoxItem,
  useDragAndDrop,
} from 'react-aria-components';
import { isCustomKey } from '../documents/custom-fields.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './manage.module.css';

const noKeys: readonly Key[] = [];

/** The visible fields of a view, and all others. A click, Enter or dragging takes a field to the other group. */
export function ColumnsField({
  shown,
  hidden,
  nameOf,
  onChange,
  isReadOnly,
}: {
  shown: readonly string[];
  hidden: readonly string[];
  nameOf: (column: string) => string;
  onChange: (shown: string[]) => void;
  isReadOnly: boolean;
}) {
  const { text } = useLanguage();
  const id = useId();
  /** For screen readers, because the field goes away from the place of the focus. */
  const [last, setLast] = useState<{ column: string; isShown: boolean }>();
  const put = (column: string, isShown: boolean) => {
    if (shown.includes(column) === isShown) return;
    onChange(isShown ? [...shown, column] : shown.filter((one) => one !== column));
    setLast({ column, isShown });
  };
  const group = { nameOf, put, isReadOnly, type: `depaper-column ${id}` };
  return (
    <fieldset className={styles.columns}>
      <legend>{text('visible-fields')}</legend>
      {!isReadOnly && <p className={styles.hint}>{text('columns-help')}</p>}
      <Group {...group} label={text('columns-shown')} columns={shown} areShown />
      {!shown.length && <p className={styles.hint}>{text('columns-usual')}</p>}
      {!isReadOnly && <Group {...group} label={text('columns-hidden')} columns={hidden} areShown={false} />}
      <p className={styles.unseen} role="status">
        {last && text(last.isShown ? 'column-shown' : 'column-hidden', { name: nameOf(last.column) })}
      </p>
    </fieldset>
  );
}

function Group({
  label,
  columns,
  areShown,
  nameOf,
  put,
  isReadOnly,
  type,
}: {
  label: string;
  columns: readonly string[];
  /** The group of the visible fields. */
  areShown: boolean;
  nameOf: (column: string) => string;
  put: (column: string, isShown: boolean) => void;
  isReadOnly: boolean;
  /** Another one for each view, so that no field lands in the card of another view. */
  type: string;
}) {
  const id = useId();
  /**
   * Each drop gives the group a new list. React Aria selects what comes into a list after a drop, again and again
   * until the selection has it, and this selection stays empty.
   */
  const [drops, setDrops] = useState(0);
  const drop = async ({ items }: DroppableCollectionRootDropEvent) => {
    const [first] = items.filter(isTextDropItem);
    if (!first) return;
    put(await first.getText(type), areShown);
    setDrops((before) => before + 1);
  };
  const { dragAndDropHooks } = useDragAndDrop({
    isDisabled: isReadOnly,
    getItems: (keys) => [...keys].map((key) => ({ [type]: String(key) })),
    acceptedDragTypes: [type],
    // The place in a group means nothing, so a field lands in the whole group and not between two others.
    getDropOperation: ({ type: target }) => (target === 'root' ? 'move' : 'cancel'),
    onRootDrop: (event) => void drop(event),
  });
  return (
    <div>
      <p id={id} className={styles.group}>
        {label}
      </p>
      <ListBox
        key={drops}
        autoFocus={drops > 0 ? 'first' : false}
        aria-labelledby={id}
        layout="grid"
        className={styles.fields ?? ''}
        dragAndDropHooks={dragAndDropHooks}
        // Without a selection, React Aria begins to drag a field after each click that comes from the keyboard. So
        // there is one that stays empty.
        {...(!isReadOnly && {
          selectionMode: 'multiple',
          selectedKeys: noKeys,
          onAction: (key) => put(String(key), !areShown),
        })}
        items={columns.map((column) => ({ id: column, name: nameOf(column) }))}
      >
        {({ id: column, name }) => (
          <ListBoxItem id={column} textValue={name} className={styles.column ?? ''}>
            {isCustomKey(column) ? <bdi>{name}</bdi> : name}
          </ListBoxItem>
        )}
      </ListBox>
    </div>
  );
}

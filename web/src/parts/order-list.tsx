import { type ReactNode, useState } from 'react';
import { Button, GridList, GridListItem, useDragAndDrop } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import { DownIcon, GripIcon, UpIcon } from './icons.tsx';
import { moved, movedBeside } from './order.ts';
import styles from './order-list.module.css';

interface Entry {
  id: number;
  title: string;
  /** Before the title. */
  picture?: ReactNode;
  /** Below the title. */
  note?: ReactNode;
}

/** A short list that the user puts into an order, by dragging or with two buttons for each entry. */
export function OrderList({
  label,
  entries,
  onOrder,
}: {
  label: string;
  entries: readonly Entry[];
  onOrder: (ids: number[]) => void;
}) {
  const { text } = useLanguage();
  /** For screen readers, because the eye sees the new place. */
  const [lastMoved, setLastMoved] = useState<number>();
  const order = entries.map(({ id }) => id);
  const move = (id: number, next: number[]) => {
    onOrder(next);
    setLastMoved(id);
  };
  const { dragAndDropHooks } = useDragAndDrop({
    getItems: (keys) => [...keys].map((key) => ({ 'text/plain': String(key) })),
    onReorder: ({ keys, target }) => {
      const [id] = [...keys].map(Number);
      if (id === undefined || target.dropPosition === 'on') return;
      move(id, movedBeside(order, id, Number(target.key), target.dropPosition));
    },
  });
  const last = entries.find(({ id }) => id === lastMoved);
  return (
    <>
      <GridList
        aria-label={label}
        className={styles.list ?? ''}
        // The buttons of a row are the way to change the order, so Tab has to reach them.
        keyboardNavigationBehavior="tab"
        items={entries}
        dependencies={[entries, text]}
        dragAndDropHooks={dragAndDropHooks}
      >
        {({ id, title, picture, note }) => {
          const index = order.indexOf(id);
          return (
            <GridListItem textValue={title} className={styles.row ?? ''}>
              <Button slot="drag" className={styles.grip ?? ''} aria-label={text('order-drag', { title })}>
                <GripIcon />
              </Button>
              {picture}
              <span className={styles.name}>
                <span dir="auto" className={styles.title} title={title}>
                  {title}
                </span>
                {note}
              </span>
              <IconButton
                label={text('order-up', { title })}
                icon={<UpIcon />}
                isDisabled={index === 0}
                onPress={() => move(id, moved(order, index, index - 1))}
              />
              <IconButton
                label={text('order-down', { title })}
                icon={<DownIcon />}
                isDisabled={index === order.length - 1}
                onPress={() => move(id, moved(order, index, index + 1))}
              />
            </GridListItem>
          );
        }}
      </GridList>
      <p className={styles.unseen} role="status">
        {last &&
          text('order-moved', {
            title: last.title,
            position: order.indexOf(last.id) + 1,
            count: entries.length,
          })}
      </p>
    </>
  );
}

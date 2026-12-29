import { type ReactNode, useState } from 'react';
import {
  Button,
  GridList,
  GridListItem,
  ListLayout,
  useDragAndDrop,
  Virtualizer,
} from 'react-aria-components';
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
  /** A page with its own heading, preview and controls. */
  content?: () => ReactNode;
}

/** A list that the user puts into an order, by dragging or with two buttons for each entry. */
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
  const positions = new Map(order.map((id, index) => [id, index]));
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
  const list = (
    <GridList
      aria-label={label}
      className={styles.list ?? ''}
      // The buttons of a row are the way to change the order, so Tab has to reach them.
      keyboardNavigationBehavior="tab"
      items={entries}
      dependencies={[entries, text]}
      dragAndDropHooks={dragAndDropHooks}
    >
      {({ id, title, picture, note, content }) => {
        const index = positions.get(id) ?? 0;
        return (
          <GridListItem textValue={title} className={`${styles.row} ${content ? styles.page : ''}`}>
            <Button slot="drag" className={styles.grip ?? ''} aria-label={text('order-drag', { title })}>
              <GripIcon />
            </Button>
            {picture}
            {content?.() ?? (
              <span className={styles.name}>
                <span dir="auto" className={styles.title} title={title}>
                  {title}
                </span>
                {note}
              </span>
            )}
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
  );
  const long = entries.length > 24 && entries[0]?.content;
  return (
    <>
      {long ? (
        <Virtualizer layout={ListLayout} layoutOptions={{ estimatedRowHeight: 150 }}>
          {list}
        </Virtualizer>
      ) : (
        list
      )}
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

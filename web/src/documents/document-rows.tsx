import {
  Button,
  GridList,
  GridListItem,
  Label,
  ListBox,
  ListBoxItem,
  ListLayout,
  Popover,
  Select,
  SelectValue,
  ToggleButton,
  Virtualizer,
} from 'react-aria-components';
import { DownIcon } from '../parts/icons.tsx';
import { UserText } from '../parts/user-text.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './document-rows.module.css';
import { formatDate } from './format.ts';
import type { ListProps } from './list-page.tsx';
import type { Order, OrderField } from './order.ts';
import { TagLabels } from './tag-label.tsx';

const orderNames: { id: OrderField; text: MessageId }[] = [
  { id: 'created', text: 'column-created' },
  { id: 'title', text: 'column-title' },
  { id: 'correspondent__name', text: 'column-correspondent' },
  { id: 'document_type__name', text: 'column-type' },
  { id: 'archive_serial_number', text: 'column-serial' },
  { id: 'page_count', text: 'column-pages' },
];

interface OrderBarProps {
  order: Order;
  onOrder: (order: Order) => void;
  /** Orders by a name that the user may not view. */
  hidden: OrderField[];
}

function OrderBar({ order, onOrder, hidden }: OrderBarProps) {
  const { text } = useLanguage();
  return (
    <div className={styles.order}>
      <Select
        value={order.field}
        onChange={(field) => onOrder({ ...order, field: field as OrderField })}
        className={styles.field ?? ''}
      >
        <Label>{text('sort-by')}</Label>
        <Button className={styles.button}>
          <SelectValue />
          <DownIcon />
        </Button>
        <Popover className={styles.popover}>
          <ListBox items={orderNames.filter(({ id }) => !hidden.includes(id))}>
            {(item) => (
              <ListBoxItem className={styles.choice} textValue={text(item.text as 'column-title')}>
                {text(item.text as 'column-title')}
              </ListBoxItem>
            )}
          </ListBox>
        </Popover>
      </Select>
      <ToggleButton
        className={styles.button}
        aria-label={text('sort-descending')}
        isSelected={order.descending}
        onChange={(descending) => onOrder({ ...order, descending })}
      >
        {order.descending ? '▼' : '▲'}
      </ToggleButton>
    </div>
  );
}

/** The list for a phone: two lines for each document. */
export function DocumentRows({
  documents,
  ordering,
  correspondents,
  documentTypes,
  tags,
  order,
  onOrder,
  onOpen,
}: ListProps) {
  const { text, code } = useLanguage();
  const hidden: OrderField[] = [];
  if (!correspondents) hidden.push('correspondent__name');
  if (!documentTypes) hidden.push('document_type__name');
  return (
    <div className={styles.list}>
      <OrderBar order={order} onOrder={onOrder} hidden={hidden} />
      <Virtualizer layout={ListLayout} layoutOptions={{ rowHeight: 64 }}>
        <GridList
          // As in the table: building new rows is faster than moving old ones.
          key={ordering}
          aria-label={text('title-documents')}
          className={styles.rows}
          items={documents}
          dependencies={[correspondents, tags]}
          onAction={(key) => onOpen(Number(key))}
          renderEmptyState={() => <p className={styles.empty}>{text('no-documents')}</p>}
        >
          {(document) => {
            const title = document.title || text('untitled', { id: document.id });
            const correspondent = correspondents?.get(document.correspondent ?? 0);
            return (
              <GridListItem className={styles.row} textValue={title}>
                <span className={styles.title}>
                  <UserText>{title}</UserText>
                </span>
                <span className={styles.date}>{formatDate(document.created, code)}</span>
                <span className={styles.correspondent}>
                  <UserText>{correspondent?.name}</UserText>
                </span>
                {tags && <TagLabels ids={document.tags} tags={tags} limit={1} />}
              </GridListItem>
            );
          }}
        </GridList>
      </Virtualizer>
    </div>
  );
}

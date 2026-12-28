import type { CSSProperties, ReactNode } from 'react';
import { Cell, Column, Row, Table, TableBody, TableHeader } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { RowCheck } from './check-field.tsx';
import styles from './choice-table.module.css';
import type { RowSelection } from './row-selection.ts';

export interface ChoiceColumn<Item> {
  id: string;
  title: string;
  /** For the columns of a CSS grid, for example `max-content`. */
  width: string;
  cell: (item: Item) => ReactNode;
  /** This column names the row for screen readers. One column needs it. */
  isName?: boolean;
  /** Only screen readers get the title, for example of a column with a sign or with buttons. */
  hasNoTitle?: boolean;
  /** A press on the title sorts the table. */
  isSortable?: boolean;
  kind?: 'text' | 'sign' | 'actions';
}

/** The order of the rows. The caller decides what a press on a title changes, and asks the server. */
export interface TableOrder {
  /** Nothing while the user has chosen no order. */
  column: string | undefined;
  descending: boolean;
  onSort: (column: string) => void;
}

/**
 * A table whose rows the user can choose, for an action on several of them, or only sort. A narrow window scrolls it
 * sideways, so leave columns out there. The document list has its own table with the same look.
 */
export function ChoiceTable<Item extends { id: number }>({
  label,
  items,
  columns,
  nameOf,
  selection,
  isFixed = () => false,
  isStacked = false,
  order,
}: {
  /** What the table lists. It is read by screen readers. */
  label: string;
  items: readonly Item[];
  columns: readonly ChoiceColumn<Item>[];
  nameOf: (item: Item) => string;
  /** Without it, the rows have no boxes. */
  selection?: Omit<RowSelection, 'choose'>;
  /** The user can do nothing with this row, so nobody can choose it. */
  isFixed?: (item: Item) => boolean;
  /** The name of a row has a line of its own, and the signs and buttons follow below it. */
  isStacked?: boolean;
  /** For a table with columns that can be sorted. */
  order?: TableOrder;
}) {
  const { text } = useLanguage();
  const widths = [...(selection ? ['max-content'] : []), ...columns.map(({ width }) => width)];
  const look = ({ kind, isName }: ChoiceColumn<Item>) =>
    kind === 'sign' ? styles.preview : kind === 'actions' ? styles.actions : isName ? styles.name : '';
  return (
    <Table
      aria-label={label}
      className={`${styles.table} ${isStacked ? styles.stacked : ''}`}
      style={{ '--columns': widths.join(' ') } as CSSProperties}
      {...(selection && {
        selectionMode: 'multiple' as const,
        selectedKeys: selection.keys,
        onSelectionChange: selection.onKeys,
      })}
      // Its preview still works.
      disabledBehavior="selection"
      disabledKeys={items.filter(isFixed).map(({ id }) => id)}
      {...(order?.column && {
        sortDescriptor: { column: order.column, direction: order.descending ? 'descending' : 'ascending' },
      })}
      onSortChange={({ column }) => order?.onSort(String(column))}
    >
      <TableHeader className={styles.head ?? ''}>
        {selection && (
          <Column id="check" className={`${styles.column} ${styles.check}`}>
            <RowCheck aria-label={text('select-rows')} />
          </Column>
        )}
        {columns.map(({ id, title, isName = false, hasNoTitle, isSortable = false }) => (
          <Column
            key={id}
            id={id}
            isRowHeader={isName}
            allowsSorting={isSortable}
            className={`${styles.column} ${isName ? styles.name : ''}`}
          >
            {hasNoTitle ? <span className={styles.unseen}>{title}</span> : title}
          </Column>
        ))}
      </TableHeader>
      <TableBody items={items} dependencies={[columns]}>
        {(item) => (
          <Row id={item.id} className={styles.row ?? ''} textValue={nameOf(item)}>
            {selection && (
              <Cell className={`${styles.cell} ${styles.check}`}>
                <RowCheck />
              </Cell>
            )}
            {columns.map((column) => (
              <Cell key={column.id} className={`${styles.cell} ${look(column)}`}>
                {column.cell(item)}
              </Cell>
            ))}
          </Row>
        )}
      </TableBody>
    </Table>
  );
}

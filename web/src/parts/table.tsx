import type { ReactNode } from 'react';
import styles from './table.module.css';

interface Column<Item> {
  /** The name of the column, for example `text('column-title')`. */
  title: string;
  cell: (item: Item) => ReactNode;
  /** Numbers stand under each other at the end of the column. */
  isNumber?: boolean;
  /** Only a screen reader gets the title, for example over a column of buttons. */
  hasNoTitle?: boolean;
}

interface TableProps<Item> {
  /** What the table lists. It is read by screen readers. */
  label: string;
  items: Item[];
  /** The first column names the row. */
  columns: Column<Item>[];
}

/**
 * A table of moderate length, for example the tags or the users. A narrow
 * window scrolls it sideways. The document list has its own table, because it
 * can have 100,000 rows.
 */
export function Table<Item extends { id: number }>({ label, items, columns }: TableProps<Item>) {
  return (
    // biome-ignore lint/a11y/noNoninteractiveTabindex: without it, the keyboard cannot scroll in every browser
    <section className={styles.area} aria-label={label} tabIndex={0}>
      <table className={styles.table}>
        <thead>
          <tr>
            {columns.map(({ title, isNumber, hasNoTitle }) => (
              <th key={title} scope="col" className={isNumber ? styles.number : undefined}>
                {hasNoTitle ? <span className={styles.unseen}>{title}</span> : title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {items.map((item) => (
            <tr key={item.id}>
              {columns.map(({ title, cell, isNumber }, index) =>
                index === 0 ? (
                  <th key={title} scope="row">
                    {cell(item)}
                  </th>
                ) : (
                  <td key={title} className={isNumber ? styles.number : undefined}>
                    {cell(item)}
                  </td>
                ),
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

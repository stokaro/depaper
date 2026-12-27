import { Column, GridList, Table, TableBody, TableHeader } from 'react-aria-components';
import type { Document } from '../api/client.ts';
import { customKey } from '../documents/custom-fields.ts';
import { fields } from '../documents/display.ts';
import cardStyles from '../documents/list/cards.module.css';
import { Item } from '../documents/list/cards.tsx';
import { useList } from '../documents/list/context.tsx';
import { DocumentRow, isAmount, isNumber, useRowHeader, useWidths } from '../documents/list/table.tsx';
import styles from '../parts/choice-table.module.css';
import { UserText } from '../parts/user-text.tsx';
import { useLanguage } from '../text/language.tsx';

/** A short list where nobody can choose documents or change the order, as on the dashboard. A click opens one. */
interface PlainProps {
  documents: Document[];
  label: string;
  onOpen: (id: number) => void;
}

/** The table without a choice and without an order to change. */
export function PlainTable({ documents, label, onOpen, isTight }: PlainProps & { isTight: boolean }) {
  const { text } = useLanguage();
  const list = useList();
  const { visible, columns } = list;
  const header = useRowHeader();
  return (
    <Table
      aria-label={label}
      className={styles.table ?? ''}
      style={useWidths(1, isTight)}
      onRowAction={(id) => onOpen(Number(id))}
    >
      <TableHeader className={styles.head ?? ''}>
        <Column id="preview" isRowHeader={header === undefined} className={styles.column ?? ''}>
          <span className={styles.unseen}>{text('labels-actions')}</span>
        </Column>
        {visible.map((id) => (
          <Column
            key={id}
            id={id}
            isRowHeader={id === header}
            className={`${styles.column} ${isNumber(id) ? styles.number : ''}`}
          >
            {text(fields[id].name)}
          </Column>
        ))}
        {columns.map((field) => (
          <Column
            key={field.id}
            id={customKey(field.id)}
            isRowHeader={field.id === header}
            className={`${styles.column} ${isAmount(field) ? styles.number : ''}`}
          >
            <UserText>{field.name}</UserText>
          </Column>
        ))}
      </TableHeader>
      <TableBody items={documents} dependencies={[list]}>
        {(document) => <DocumentRow document={document} isPlain />}
      </TableBody>
    </Table>
  );
}

/** The cards without a choice. */
export function PlainCards({ documents, isLarge, label, onOpen }: PlainProps & { isLarge: boolean }) {
  const list = useList();
  return (
    <GridList
      aria-label={label}
      className={isLarge ? cardStyles.stack : cardStyles.grid}
      layout={isLarge ? 'stack' : 'grid'}
      keyboardNavigationBehavior="tab"
      items={documents}
      dependencies={[list, isLarge]}
      onAction={(id) => onOpen(Number(id))}
    >
      {(document) => <Item document={document} isLarge={isLarge} />}
    </GridList>
  );
}

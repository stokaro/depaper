import type { CSSProperties } from 'react';
import { Cell, Column, Row, Table, TableBody, TableHeader } from 'react-aria-components';
import type { CustomField, Document } from '../../api/client.ts';
import { RowCheck } from '../../parts/check-field.tsx';
import styles from '../../parts/choice-table.module.css';
import { insideRow } from '../../parts/row-link.tsx';
import { UserText } from '../../parts/user-text.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import { customKey } from '../custom-fields.ts';
import { type FieldId, fields } from '../display.ts';
import type { Order, OrderField } from '../list-address.ts';
import { useList } from './context.tsx';
import { CustomCell } from './custom.tsx';
import { Attribute, Download, Notes, Preview, Serial, Shared, Tags, TitleLink, useTitle } from './parts.tsx';
import type { FormProps } from './types.ts';

export const isNumber = (id: FieldId) => id === 'pagecount';
export const isAmount = ({ data_type }: CustomField) => ['integer', 'float', 'monetary'].includes(data_type);

const customWidths: Record<CustomField['data_type'], string> = {
  string: 'minmax(8rem, 1fr)',
  longtext: 'minmax(10rem, 1fr)',
  url: 'minmax(10rem, 1fr)',
  date: 'max-content',
  boolean: 'max-content',
  integer: 'max-content',
  float: 'max-content',
  monetary: 'max-content',
  documentlink: 'minmax(12rem, 1.5fr)',
  select: 'minmax(7rem, 1fr)',
};

function Value({ id, document }: { id: FieldId; document: Document }) {
  const dates = useFormats();
  switch (id) {
    case 'title':
      return <TitleLink document={document} />;
    case 'correspondent':
      return <Attribute field="correspondent" id={document.correspondent} />;
    case 'created':
      return dates.day(document.created);
    case 'documenttype':
      return <Attribute field="document_type" id={document.document_type} />;
    case 'tag':
      return <Tags ids={document.tags} limit={2} />;
    case 'asn':
      return document.archive_serial_number !== null && <Serial number={document.archive_serial_number} />;
    case 'pagecount':
      return document.page_count;
    case 'storagepath':
      return <Attribute field="storage_path" id={document.storage_path} />;
    case 'owner':
      return <Attribute field="owner" id={document.owner} />;
    case 'note':
      return document.notes.length > 0 && <Notes document={document} />;
    case 'shared':
      return document.is_shared_by_requester && <Shared />;
    case 'added':
      return dates.dayOf(document.added);
  }
}

export function DocumentRow({
  document,
  opened,
  refOf,
  isPlain = false,
}: Partial<Pick<FormProps, 'opened' | 'refOf'>> & { document: Document; isPlain?: boolean }) {
  const { visible, columns } = useList();
  const title = useTitle(document);
  return (
    <Row
      ref={refOf?.(document.id)}
      id={document.id}
      className={styles.row ?? ''}
      textValue={title}
      data-document={document.id}
      data-opened={document.id === opened || undefined}
    >
      {!isPlain && (
        <Cell className={`${styles.cell} ${styles.check}`}>
          <RowCheck />
        </Cell>
      )}
      <Cell className={`${styles.cell} ${styles.preview}`}>
        <Preview document={document} />
        {isPlain && (
          <span {...insideRow}>
            <Download document={document} />
          </span>
        )}
      </Cell>
      {visible.map((id) => (
        <Cell key={id} className={`${styles.cell} ${isNumber(id) ? styles.number : ''}`}>
          <Value id={id} document={document} />
        </Cell>
      ))}
      {columns.map((field) => (
        <Cell key={field.id} className={`${styles.cell} ${isAmount(field) ? styles.number : ''}`}>
          <CustomCell document={document} field={field} />
        </Cell>
      ))}
    </Row>
  );
}

/**
 * The columns of the list, the first one or two for the controls of a row. With `isTight`, all of them have to fit into
 * the window, so a long text gets shorter.
 */
export function useWidths(controls: number, isTight = false): CSSProperties {
  const { visible, columns } = useList();
  const own = [
    ...visible.map((id) => fields[id].width),
    ...columns.map(({ data_type }) => customWidths[data_type]),
  ];
  const widths = [
    ...Array.from({ length: controls }, () => 'max-content'),
    ...own.map((width) => (isTight && width !== 'max-content' ? 'minmax(0, 1fr)' : width)),
  ];
  return { '--columns': widths.join(' ') } as CSSProperties;
}

/** A row needs a name for screen readers: its title, or the first column of a view without it. */
export function useRowHeader(): FieldId | number | undefined {
  const { visible, columns } = useList();
  return visible.includes('title') ? 'title' : (visible[0] ?? columns[0]?.id);
}

/** One line for each document. A narrow window scrolls it sideways inside of its own area. */
export function DocumentTable({
  documents,
  order,
  onOrder,
  selected,
  onSelect,
  opened,
  refOf,
}: FormProps & { order: Order | undefined; onOrder: (field: OrderField) => void }) {
  const { text } = useLanguage();
  const list = useList();
  const { visible, columns } = list;
  const header = useRowHeader();
  return (
    <Table
      aria-label={text('title-documents')}
      className={styles.table ?? ''}
      style={useWidths(2)}
      selectionMode="multiple"
      // The page decides what Escape does (#150).
      escapeKeyBehavior="none"
      selectedKeys={selected}
      onSelectionChange={onSelect}
      sortDescriptor={
        order && { column: order.field, direction: order.descending ? 'descending' : 'ascending' }
      }
      onSortChange={({ column }) => onOrder(column as OrderField)}
    >
      <TableHeader className={styles.head ?? ''}>
        <Column id="check" className={`${styles.column} ${styles.check}`}>
          <RowCheck aria-label={text('select-page')} />
        </Column>
        <Column id="preview" className={styles.column ?? ''}>
          <span className={styles.unseen}>{text('section-preview')}</span>
        </Column>
        {visible.map((id) => {
          const field = fields[id];
          const sort = 'sort' in field ? field.sort : undefined;
          return (
            <Column
              key={id}
              id={sort ?? id}
              isRowHeader={id === header}
              allowsSorting={!!order && !!sort}
              className={`${styles.column} ${isNumber(id) ? styles.number : ''}`}
            >
              {text(field.name)}
            </Column>
          );
        })}
        {columns.map((field) => (
          <Column
            key={field.id}
            id={customKey(field.id)}
            isRowHeader={field.id === header}
            allowsSorting={!!order}
            className={`${styles.column} ${isAmount(field) ? styles.number : ''}`}
          >
            <UserText>{field.name}</UserText>
          </Column>
        ))}
      </TableHeader>
      <TableBody items={documents} dependencies={[list, opened]}>
        {(document) => <DocumentRow document={document} opened={opened} refOf={refOf} />}
      </TableBody>
    </Table>
  );
}

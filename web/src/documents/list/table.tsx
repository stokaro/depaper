import type { CSSProperties } from 'react';
import { Cell, Column, Row, Table, TableBody, TableHeader } from 'react-aria-components';
import type { Document } from '../../api/client.ts';
import { useLanguage } from '../../text/language.tsx';
import { useDates } from '../dates.ts';
import { type FieldId, fields } from '../display.ts';
import type { Order, OrderField } from '../list-address.ts';
import { useList } from './context.tsx';
import { Attribute, Notes, Preview, Serial, Shared, Tags, TitleLink, useTitle } from './parts.tsx';
import styles from './table.module.css';
import type { FormProps } from './types.ts';

const isNumber = (id: FieldId) => id === 'pagecount';

function Value({ id, document }: { id: FieldId; document: Document }) {
  const dates = useDates();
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

function DocumentRow({
  document,
  visible,
  refOf,
}: Pick<FormProps, 'refOf'> & { document: Document; visible: FieldId[] }) {
  const title = useTitle(document);
  return (
    <Row
      ref={refOf(document.id)}
      id={document.id}
      className={styles.row ?? ''}
      textValue={title}
      data-document={document.id}
    >
      <Cell className={`${styles.cell} ${styles.preview}`}>
        <Preview document={document} />
      </Cell>
      {visible.map((id) => (
        <Cell key={id} className={`${styles.cell} ${isNumber(id) ? styles.number : ''}`}>
          <Value id={id} document={document} />
        </Cell>
      ))}
    </Row>
  );
}

/** One line for each document. A narrow window scrolls it sideways inside of its own area. */
export function DocumentTable({
  documents,
  order,
  onOrder,
  selected,
  onSelect,
  onOpen,
  refOf,
}: FormProps & { order: Order; onOrder: (field: OrderField) => void }) {
  const { text } = useLanguage();
  const list = useList();
  const { visible } = list;
  return (
    <Table
      aria-label={text('title-documents')}
      className={styles.table ?? ''}
      style={
        { '--columns': ['max-content', ...visible.map((id) => fields[id].width)].join(' ') } as CSSProperties
      }
      selectionMode="single"
      selectionBehavior="replace"
      selectedKeys={selected}
      onSelectionChange={onSelect}
      sortDescriptor={{ column: order.field, direction: order.descending ? 'descending' : 'ascending' }}
      onSortChange={({ column }) => onOrder(column as OrderField)}
      onRowAction={(key) => onOpen(Number(key))}
    >
      <TableHeader className={styles.head ?? ''}>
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
              isRowHeader={id === 'title'}
              allowsSorting={!!sort}
              className={`${styles.column} ${isNumber(id) ? styles.number : ''}`}
            >
              {text(field.name)}
            </Column>
          );
        })}
      </TableHeader>
      <TableBody items={documents} dependencies={[list, visible]}>
        {(document) => <DocumentRow document={document} visible={visible} refOf={refOf} />}
      </TableBody>
    </Table>
  );
}

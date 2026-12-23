import {
  Cell,
  Column,
  ResizableTableContainer,
  Row,
  Table,
  TableBody,
  TableHeader,
  TableLayout,
  Virtualizer,
} from 'react-aria-components';
import { RowLink } from '../parts/row-link.tsx';
import { UserText } from '../parts/user-text.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './document-table.module.css';
import { formatDate } from './format.ts';
import type { ListProps } from './list-page.tsx';
import type { OrderField } from './order.ts';
import { TagLabels } from './tag-label.tsx';

const rowHeight = 34;

/** The table for wide windows. Only the visible rows are in the page, so 10,000 of them stay fast. */
export function DocumentTable({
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
  return (
    <ResizableTableContainer
      className={styles.scroller}
      // Firefox stops with Tab at each area that scrolls. The rows take the keyboard here.
      ref={(area) => area?.setAttribute('tabindex', '-1')}
    >
      <Virtualizer layout={TableLayout} layoutOptions={{ rowHeight, headingHeight: rowHeight }}>
        <Table
          aria-label={text('title-documents')}
          className={styles.table}
          selectionMode="single"
          selectionBehavior="replace"
          sortDescriptor={{ column: order.field, direction: order.descending ? 'descending' : 'ascending' }}
          onSortChange={({ column, direction }) =>
            onOrder({ field: column as OrderField, descending: direction === 'descending' })
          }
          onRowAction={(key) => onOpen(Number(key))}
        >
          <TableHeader className={styles.head}>
            <Column id="title" isRowHeader allowsSorting width="3fr" minWidth={220} className={styles.column}>
              {text('column-title')}
            </Column>
            {correspondents && (
              <Column
                id="correspondent__name"
                allowsSorting
                width="2fr"
                minWidth={150}
                className={styles.column}
              >
                {text('column-correspondent')}
              </Column>
            )}
            <Column id="created" allowsSorting width={112} className={styles.column}>
              {text('column-created')}
            </Column>
            {documentTypes && (
              <Column id="document_type__name" allowsSorting width={136} className={styles.column}>
                {text('column-type')}
              </Column>
            )}
            {tags && (
              <Column id="tags" width="2fr" minWidth={180} className={styles.column}>
                {text('column-tags')}
              </Column>
            )}
            <Column id="archive_serial_number" allowsSorting width={104} className={styles.column}>
              {text('column-serial')}
            </Column>
            <Column id="page_count" allowsSorting width={84} className={`${styles.column} ${styles.pages}`}>
              {text('column-pages')}
            </Column>
          </TableHeader>
          <TableBody
            // Building new rows takes less than half of the time that moving 10,000 old ones takes.
            key={ordering}
            items={documents}
            dependencies={[correspondents, documentTypes, tags]}
            renderEmptyState={() => <p className={styles.empty}>{text('no-documents')}</p>}
          >
            {(document) => {
              const title = document.title || text('untitled', { id: document.id });
              return (
                <Row className={styles.row} textValue={title}>
                  <Cell className={styles.cell}>
                    <RowLink to={`/documents/${document.id}/details`}>
                      <UserText>{title}</UserText>
                    </RowLink>
                  </Cell>
                  {correspondents && (
                    <Cell className={styles.cell}>
                      <UserText>{correspondents.get(document.correspondent ?? 0)?.name}</UserText>
                    </Cell>
                  )}
                  <Cell className={styles.cell}>{formatDate(document.created, code)}</Cell>
                  {documentTypes && (
                    <Cell className={styles.cell}>
                      <UserText>{documentTypes.get(document.document_type ?? 0)?.name}</UserText>
                    </Cell>
                  )}
                  {tags && (
                    <Cell className={styles.cell}>
                      <TagLabels ids={document.tags} tags={tags} limit={2} />
                    </Cell>
                  )}
                  <Cell className={styles.cell}>
                    {document.archive_serial_number !== null && (
                      <span className={styles.serial}>{document.archive_serial_number}</span>
                    )}
                  </Cell>
                  <Cell className={`${styles.cell} ${styles.pages}`}>{document.page_count}</Cell>
                </Row>
              );
            }}
          </TableBody>
        </Table>
      </Virtualizer>
    </ResizableTableContainer>
  );
}

import { useQuery } from '@tanstack/react-query';
import { useNavigate, useSearchParams } from 'react-router';
import type { Document, Name, Tag } from '../api/client.ts';
import { documentsQuery } from '../api/queries.ts';
import { useNarrow } from '../parts/media.ts';
import { Failure, Message } from '../parts/message.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { useLanguage } from '../text/language.tsx';
import { DocumentRows } from './document-rows.tsx';
import { DocumentTable } from './document-table.tsx';
import styles from './list-page.module.css';
import { useNames } from './names.ts';
import { filtersFrom, type Order, orderFrom, orderParameters, unknownFilters } from './order.ts';

export interface ListProps {
  documents: Document[];
  /** The order in which the documents arrived. While others load, it differs from `order`. */
  ordering: string;
  /** Names are undefined if the user may not view this type. The list has no column for it then. */
  correspondents: Map<number, Name> | undefined;
  documentTypes: Map<number, Name> | undefined;
  tags: Map<number, Tag> | undefined;
  order: Order;
  onOrder: (order: Order) => void;
  onOpen: (id: number) => void;
}

const none = new Map<number, never>();

export function DocumentListPage() {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const navigate = useNavigate();
  const narrow = useNarrow('phone');
  const order = orderFrom(address);
  const documents = useQuery(
    documentsQuery(`${order.descending ? '-' : ''}${order.field}`, filtersFrom(address)),
  );
  const { correspondents, documentTypes, tags } = useNames();
  const failed = [documents, correspondents, documentTypes, tags].filter((query) => query.isError);
  const unknown = unknownFilters(address);
  const Form = narrow ? DocumentRows : DocumentTable;

  return (
    <div className={styles.page}>
      <PageTitle page={text('title-documents')} />
      <header className={styles.heading}>
        <h1>{text('title-documents')}</h1>
        <p role="status">
          {documents.isFetching
            ? text('loading')
            : documents.data && text('document-count', { count: documents.data.count })}
        </p>
      </header>
      {failed.length > 0 && (
        <div className={styles.failure}>
          <Failure error={failed[0]?.error} onRetry={() => failed.forEach((query) => void query.refetch())} />
        </div>
      )}
      {address.has('view') && (
        <div className={styles.failure}>
          <Message kind="info">{text('saved-view-planned')}</Message>
        </div>
      )}
      {unknown.length > 0 && (
        <div className={styles.failure}>
          <Message kind="info">{text('unknown-filters', { names: unknown.join(', ') })}</Message>
        </div>
      )}
      {documents.data && (
        <Form
          documents={documents.data.results}
          ordering={documents.data.ordering}
          correspondents={correspondents.isEnabled ? (correspondents.data ?? none) : undefined}
          documentTypes={documentTypes.isEnabled ? (documentTypes.data ?? none) : undefined}
          tags={tags.isEnabled ? (tags.data ?? none) : undefined}
          order={order}
          onOrder={(next) => setAddress((current) => orderParameters(current, next))}
          onOpen={(id) => navigate(`/documents/${id}/details`)}
        />
      )}
    </div>
  );
}

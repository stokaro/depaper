import { useQuery } from '@tanstack/react-query';
import { lazy, Suspense } from 'react';
import { Link, NavLink, useParams } from 'react-router';
import { apiAddress, issueAddress } from '../address.ts';
import { documentQuery } from '../api/queries.ts';
import { type SectionName, sections } from '../pages/documents.ts';
import { Boundary } from '../parts/boundary.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { BackIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Failure, Message } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { DocumentForm } from './document-form.tsx';
import styles from './document-page.module.css';
import { useNames } from './names.ts';

// The viewer is large and only needed when a preview is visible.
const PdfViewer = lazy(() => import('../viewer/pdf-viewer.tsx'));

/** Undefined without the right to view this type. */
function choices<Item>({ data, isEnabled }: { data: Map<number, Item> | undefined; isEnabled: boolean }) {
  return isEnabled && data ? [...data.values()] : undefined;
}

export function DocumentPage() {
  const { text } = useLanguage();
  const { id = '', section } = useParams();
  const narrow = useNarrow('laptop');
  const document = useQuery(documentQuery(Number(id)));
  const { correspondents, documentTypes, tags } = useNames();
  const lists = [correspondents, documentTypes, tags].filter((query) => query.isEnabled);
  // A page that is already there stays when loading it again fails. It can have entries that are not saved.
  const failed = [document, ...lists].find((query) => query.isLoadingError);

  if (failed) {
    return (
      <Page title={text('title-documents')}>
        <Failure error={failed.error} onRetry={() => failed.refetch()} />
        <Link to="/documents">{text('back-to-documents')}</Link>
      </Page>
    );
  }
  if (!document.data || lists.some((query) => !query.data)) {
    return <Loading />;
  }

  const title = document.data.title || text('untitled', { id });
  const preview = section === 'preview';
  const { name, planned }: { name: MessageId; planned?: number } = sections[section as SectionName];
  return (
    <div className={styles.page}>
      <PageTitle page={title} />
      <div className={styles.top}>
        <header className={styles.heading}>
          <Link to="/documents" className={styles.back} aria-label={text('back-to-documents')}>
            <BackIcon />
          </Link>
          <h1>
            <bdi>{title}</bdi>
          </h1>
          <CopyId id={document.data.id} />
        </header>
        {planned && (
          <div className={styles.planned}>
            <Message
              kind="info"
              actions={
                <a href={issueAddress(planned)} target="_blank" rel="noreferrer">
                  {text('planned-page-task', { number: String(planned) })}
                </a>
              }
            >
              <p>{text('section-planned', { section: text(name) })}</p>
            </Message>
          </div>
        )}
        {narrow && (
          <nav className={styles.sections} aria-label={text('document-sections')}>
            <NavLink to={`/documents/${id}/details`} replace>
              {text('section-details')}
            </NavLink>
            <NavLink to={`/documents/${id}/preview`} replace>
              {text('section-preview')}
            </NavLink>
          </nav>
        )}
      </div>
      {/* The form stays in the page while the preview is open, so that no entry is lost. */}
      <div className={styles.form} hidden={narrow && preview}>
        <DocumentForm
          key={id}
          document={document.data}
          correspondents={choices(correspondents)}
          documentTypes={choices(documentTypes)}
          tags={choices(tags)}
        />
      </div>
      {(!narrow || preview) && (
        <Boundary
          key={id}
          fallback={
            <p role="alert" className={styles.message}>
              {text('preview-failed')}
            </p>
          }
        >
          <Suspense fallback={<Loading />}>
            <PdfViewer address={apiAddress(`/api/documents/${Number(id)}/preview/`)} />
          </Suspense>
        </Boundary>
      )}
    </div>
  );
}

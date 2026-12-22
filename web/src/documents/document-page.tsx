import { useQuery } from '@tanstack/react-query';
import { lazy, Suspense } from 'react';
import { Link, NavLink, useParams } from 'react-router';
import { apiAddress } from '../address.ts';
import { RequestError } from '../api/client.ts';
import { correspondentsQuery, documentQuery, documentTypesQuery, tagsQuery } from '../api/queries.ts';
import { Boundary } from '../parts/boundary.tsx';
import { ActionButton } from '../parts/button.tsx';
import { BackIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { PageTitle } from '../parts/page-title.tsx';
import { useLanguage } from '../text/language.tsx';
import { DocumentForm } from './document-form.tsx';
import styles from './document-page.module.css';

// The viewer is large and only needed when a preview is visible.
const PdfViewer = lazy(() => import('../viewer/pdf-viewer.tsx'));

export function DocumentPage() {
  const { text } = useLanguage();
  const { id = '', section } = useParams();
  const narrow = useNarrow('tablet');
  const document = useQuery(documentQuery(Number(id)));
  const correspondents = useQuery(correspondentsQuery);
  const documentTypes = useQuery(documentTypesQuery);
  const tags = useQuery(tagsQuery);
  const lists = [correspondents, documentTypes, tags];
  // A page that is already there stays when loading it again fails. It can have entries that are not saved.
  const failed = [document, ...lists].find((query) => query.isLoadingError);

  if (failed) {
    const missing = failed.error instanceof RequestError && failed.error.status === 404;
    return (
      <div className={styles.message} role="alert">
        <PageTitle page={text('documents')} />
        <p>{text(missing ? 'document-missing' : 'load-failed')}</p>
        {!missing && <ActionButton onPress={() => failed.refetch()}>{text('try-again')}</ActionButton>}
        <Link to="/documents">{text('back-to-documents')}</Link>
      </div>
    );
  }
  if (!document.data || !correspondents.data || !documentTypes.data || !tags.data) {
    return <Loading />;
  }

  const title = document.data.title || text('untitled', { id });
  const preview = section === 'preview';
  return (
    <div className={styles.page}>
      <PageTitle page={title} />
      <header className={styles.heading}>
        <Link to="/documents" className={styles.back} aria-label={text('back-to-documents')}>
          <BackIcon />
        </Link>
        <h1>{title}</h1>
      </header>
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
      {/* The form stays in the page while the preview is open, so that no entry is lost. */}
      <div className={styles.form} hidden={narrow && preview}>
        <DocumentForm
          key={id}
          document={document.data}
          correspondents={[...correspondents.data.values()]}
          documentTypes={[...documentTypes.data.values()]}
          tags={[...tags.data.values()]}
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

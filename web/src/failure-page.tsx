import { isRouteErrorResponse, Link, useRouteError } from 'react-router';
import styles from './failure-page.module.css';
import { ActionButton } from './parts/button.tsx';
import { useLanguage } from './text/language.tsx';

/** Stands in the place of a page that does not exist or that failed. */
export function FailurePage() {
  const { text } = useLanguage();
  const error = useRouteError();
  const missing = isRouteErrorResponse(error) && error.status === 404;
  return (
    <div className={styles.failure}>
      <div role="alert">
        <h1>{text(missing ? 'page-missing' : 'page-failed')}</h1>
        {!missing && <p>{text('page-failed-reason')}</p>}
      </div>
      {!missing && <ActionButton onPress={() => location.reload()}>{text('load-again')}</ActionButton>}
      <Link to="/documents">{text('back-to-documents')}</Link>
    </div>
  );
}

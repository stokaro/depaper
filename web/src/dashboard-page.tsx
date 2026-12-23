import { useQuery } from '@tanstack/react-query';
import { pageAddress } from './address.ts';
import { myselfQuery } from './api/queries.ts';
import styles from './dashboard-page.module.css';
import { PageTitle } from './parts/page-title.tsx';
import { useLanguage } from './text/language.tsx';

/** The first page after the sign-in. #52 gives it its content. */
export function DashboardPage() {
  const { text } = useLanguage();
  const { data: myself } = useQuery(myselfQuery);
  return (
    <div className={styles.dashboard}>
      <PageTitle page={text('dashboard')} />
      <h1>{text('dashboard')}</h1>
      {myself && <p>{text('signed-in-as', { name: myself.user.username })}</p>}
      {/* The server ends the session, so this is no page of the interface. */}
      <a href={pageAddress('accounts/logout/')}>{text('sign-out')}</a>
    </div>
  );
}

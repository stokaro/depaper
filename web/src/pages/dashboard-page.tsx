import { Link } from 'react-router';
import { issueAddress } from '../address.ts';
import { Page } from '../parts/page.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { may } from './table.ts';

/** The first page after the sign-in. #153 adds the saved views and the statistics. */
export function DashboardPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  return (
    <Page title={text('title-dashboard')}>
      {may(myself, 'view_document') && (
        <p>
          <Link to="/documents">{text('open-documents')}</Link>
        </p>
      )}
      <p>{text('dashboard-planned')}</p>
      <p>
        <a href={issueAddress(153)} target="_blank" rel="noreferrer">
          {text('planned-page-task', { number: '153' })}
        </a>
      </p>
    </Page>
  );
}

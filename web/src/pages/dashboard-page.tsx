import { Link } from 'react-router';
import { issueAddress } from '../address.ts';
import { Page } from '../parts/page.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useShownViews } from '../views/shown-views.ts';
import { ViewPicture } from '../views/view-picture.tsx';
import styles from '../views/views.module.css';
import { may } from './table.ts';

/** The first page after the sign-in. #153 adds the documents of the saved views, and the statistics. */
export function DashboardPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const views = useShownViews('dashboard');
  return (
    <Page title={text('title-dashboard')}>
      {may(myself, 'view_document') && (
        <p>
          <Link to="/documents">{text('open-documents')}</Link>
        </p>
      )}
      {views.length > 0 && (
        <ul className={styles.links} aria-label={text('title-saved-views')}>
          {views.map(({ id, name, icon }) => (
            <li key={id}>
              <Link to={`/view/${id}`}>
                <ViewPicture name={icon} />
                <span dir="auto">{name}</span>
              </Link>
            </li>
          ))}
        </ul>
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

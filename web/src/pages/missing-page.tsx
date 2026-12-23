import { Link } from 'react-router';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';

/**
 * For an address without a page, and for an object that does not exist or that
 * the user may not see. It must not tell which of them it is.
 */
export function MissingPage() {
  const { text } = useLanguage();
  return (
    <Page title={text('title-missing')}>
      <p>{text('missing-page')}</p>
      <p>
        <Link to="/dashboard">{text('back-to-dashboard')}</Link>
      </p>
    </Page>
  );
}

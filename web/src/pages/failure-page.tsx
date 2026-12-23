import { Link } from 'react-router';
import { ActionButton } from '../parts/button.tsx';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';

/** Stands in the place of a page that failed, for example because its script is gone after an update. */
export function FailurePage() {
  const { text } = useLanguage();
  return (
    <Page title={text('title-failed')}>
      <p role="alert">{text('failed-page')}</p>
      <ActionButton main onPress={() => location.reload()}>
        {text('load-again')}
      </ActionButton>
      <p>
        <Link to="/dashboard">{text('back-to-dashboard')}</Link>
      </p>
    </Page>
  );
}

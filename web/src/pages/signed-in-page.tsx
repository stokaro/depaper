import { useEffect } from 'react';
import { Link } from 'react-router';
import { Page } from '../parts/page.tsx';
import { type TabMessage, tabs } from '../start/load.ts';
import { useLanguage } from '../text/language.tsx';

/** The end of a sign-in that another window has opened. It tells the other window and closes itself. */
export function SignedInPage() {
  const { text } = useLanguage();
  useEffect(() => {
    tabs.postMessage('signed-in' satisfies TabMessage);
    if (window.opener) window.close();
  }, []);
  return (
    <main>
      <Page title={text('title-signed-in')}>
        <p>{text('signed-in-page')}</p>
        <p>
          <Link to="/dashboard">{text('stay-here')}</Link>
        </p>
      </Page>
    </main>
  );
}

import { type ComponentType, useEffect, useState } from 'react';
import { pageAddress } from '../address.ts';
import { Popups } from '../notices/popups.tsx';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';

/** For a user whose rights do not cover the interface itself. */
export function NoAccess() {
  const { text } = useLanguage();
  const [Status, setStatus] = useState<ComponentType>();
  useEffect(() => {
    // Keep the explanation and the sign-out link usable even if the status cannot load.
    void import('../system/status-button.tsx').then(
      ({ StatusButton }) => setStatus(() => StatusButton),
      () => undefined,
    );
  }, []);
  return (
    <main>
      <Page title={text('title-no-access')}>
        <p>{text('no-access')}</p>
        <p>{text('no-access-help', { right: 'view_uisettings' })}</p>
        {Status && <Status />}
        <p>
          <a href={pageAddress('accounts/logout/')}>{text('sign-out')}</a>
        </p>
      </Page>
      <Popups />
    </main>
  );
}

import { pageAddress } from '../address.ts';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';

/** For a user whose rights do not cover the interface itself. */
export function NoAccess() {
  const { text } = useLanguage();
  return (
    <main>
      <Page title={text('title-no-access')}>
        <p>{text('no-access')}</p>
        <p>{text('no-access-help', { right: 'view_uisettings' })}</p>
        <p>
          <a href={pageAddress('accounts/logout/')}>{text('sign-out')}</a>
        </p>
      </Page>
    </main>
  );
}

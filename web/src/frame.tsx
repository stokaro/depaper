import { useEffect, useRef } from 'react';
import { NavLink, Outlet, useHref, useLocation } from 'react-router';
import styles from './frame.module.css';
import { useLanguage } from './text/language.tsx';

/** The frame around every page: product name, navigation and the place for the page itself. */
export function Frame() {
  const { text } = useLanguage();
  const content = useRef<HTMLElement>(null);
  const { pathname, search } = useLocation();
  // A bare #content would lead to <base href>, which is another page.
  const contentAddress = useHref({ pathname, search, hash: '#content' });
  // The last part of a document address is a section of the same page.
  const page = pathname.split('/').slice(0, 3).join('/');
  const shownPage = useRef(page);

  // A screen reader starts to read at the new page, as after a full page load.
  useEffect(() => {
    if (shownPage.current !== page) content.current?.focus();
    shownPage.current = page;
  }, [page]);

  return (
    <div className={styles.frame}>
      <a className={styles.skip} href={contentAddress}>
        {text('skip-to-content')}
      </a>
      <header className={styles.cabinet}>
        <p className={styles.name} translate="no">
          {'Depaper'}
        </p>
        <nav aria-label={text('navigation')}>
          <ul className={styles.tabs}>
            <li>
              <NavLink to="/dashboard">{text('dashboard')}</NavLink>
            </li>
            <li>
              <NavLink to="/documents">{text('documents')}</NavLink>
            </li>
          </ul>
        </nav>
      </header>
      <main id="content" ref={content} tabIndex={-1} className={styles.content}>
        <Outlet />
      </main>
    </div>
  );
}

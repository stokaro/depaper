import type { ReactNode } from 'react';
import styles from './page.module.css';
import { PageTitle } from './page-title.tsx';

interface PageProps {
  title: string;
  /** Buttons for the whole page, next to the heading. */
  actions?: ReactNode;
  /** The one element in it gets the rest of the window, for example for an area that scrolls by itself. */
  isFilled?: boolean;
  children?: ReactNode;
}

/** The heading and the content of a page, and its name in the browser tab. */
export function Page({ title, actions, isFilled = false, children }: PageProps) {
  return (
    <div className={`${styles.page} ${isFilled ? styles.filled : ''}`}>
      <PageTitle page={title} />
      <header className={styles.heading}>
        <h1>{title}</h1>
        {actions}
      </header>
      {children}
    </div>
  );
}

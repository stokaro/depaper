import type { ReactNode } from 'react';
import styles from './list-line.module.css';
import { Pager } from './pager.tsx';

/**
 * The line below a list. It says how many entries there are and how many are chosen, and it has the pages. It
 * keeps its height, so that a click on a row does not move anything.
 */
export function ListLine({
  children,
  isBusy,
  page,
  pages,
  onPage,
}: {
  children: ReactNode;
  /** A screen reader waits with the numbers until they are right. */
  isBusy: boolean;
  page: number;
  pages: number;
  onPage: (page: number) => void;
}) {
  return (
    <div className={styles.line}>
      <p role="status" aria-busy={isBusy}>
        {children}
      </p>
      <Pager page={page} pages={pages} onPage={onPage} />
    </div>
  );
}

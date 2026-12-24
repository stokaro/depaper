import type { ReactNode } from 'react';
import styles from './tabs.module.css';

/**
 * The parts of a page as the tabs of a folder. Each one is a link, because each part has an address. The link
 * of the open part has `aria-current="page"`, as `NavLink` gives it.
 */
export const Tabs = ({ label, children }: { label: string; children: ReactNode }) => (
  <nav className={styles.tabs} aria-label={label}>
    {children}
  </nav>
);

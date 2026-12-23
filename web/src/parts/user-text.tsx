import styles from './user-text.module.css';

/**
 * A title or a name in one line. It can run in the other direction than the
 * page, for example an Arabic title in an English interface. The line then
 * begins at the right end and is cut at the left one. It stays at the side
 * where the other lines of the list are.
 */
export function UserText({ children }: { children: string | undefined }) {
  return (
    <span dir="auto" className={styles.text}>
      {children}
    </span>
  );
}

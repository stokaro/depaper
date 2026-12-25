import { Link } from 'react-router';
import type { Document } from '../../api/client.ts';
import { useLanguage } from '../../text/language.tsx';
import styles from './section.module.css';

export interface DuplicatesSectionProps {
  duplicates: Document['duplicate_documents'];
  /** Whether the user can open the trash. */
  seesTrash: boolean;
}

/** The other documents with the same file. The server lists only the ones that the user may see. */
export function DuplicatesSection({ duplicates, seesTrash }: DuplicatesSectionProps) {
  const { text } = useLanguage();
  return (
    <section className={styles.section} aria-label={text('section-duplicates')}>
      <p className={styles.soft}>{text('duplicates-help')}</p>
      <ul className={styles.list}>
        {duplicates.map(({ id, title, deleted_at }) => {
          const name = <bdi>{title || text('untitled', { id: String(id) })}</bdi>;
          return (
            <li key={id} className={styles.entry}>
              {deleted_at === null && <Link to={`/documents/${id}/details`}>{name}</Link>}
              {deleted_at !== null && (seesTrash ? <Link to="/trash">{name}</Link> : name)}
              {deleted_at !== null && <span className={styles.mark}>{text('duplicate-in-trash')}</span>}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

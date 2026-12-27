import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './account-dialog.module.css';
import { type Rights, rightSections } from './rights.ts';
import { RightsMatrix, unseenRights } from './rights-matrix.tsx';

/** The table of the rights with its heading and what a person has to know about it. */
export function RightsFields({
  rights,
  isLimited,
  onChange,
  error,
}: {
  rights: Rights;
  /** The person at the screen lacks some rights, and cannot give them. */
  isLimited: boolean;
  onChange: (own: string[]) => void;
  error: string | undefined;
}) {
  const { text } = useLanguage();
  const sections = rightSections(useMyself().settings.auditlog_enabled === true);
  const unseen = unseenRights(sections, rights);
  return (
    <section className={styles.rights} aria-label={text('rights')}>
      <h3>{text('rights')}</h3>
      <p className={styles.hint}>{text(rights.isSuperuser ? 'rights-superuser' : 'rights-help')}</p>
      {isLimited && !rights.isSuperuser && <p className={styles.hint}>{text('rights-limited')}</p>}
      {error && <p className={styles.error}>{error}</p>}
      <RightsMatrix sections={sections} rights={rights} onChange={onChange} />
      {unseen > 0 && !rights.isSuperuser && (
        <p className={styles.hint}>{text('rights-unseen', { count: unseen })}</p>
      )}
    </section>
  );
}

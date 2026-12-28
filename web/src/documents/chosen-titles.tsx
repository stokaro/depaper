import { useLanguage } from '../text/language.tsx';
import styles from './chosen-titles.module.css';

/** How many titles a dialog shows. */
const most = 10;

/**
 * The first titles of the documents that somebody else will get, so that the user sees a mistake in the selection
 * before it is too late.
 */
export function ChosenTitles({
  count,
  titles = [],
}: {
  count: number;
  /** Missing until the page knows them. */
  titles: readonly string[] | undefined;
}) {
  const { text } = useLanguage();
  const shown = titles.slice(0, most);
  return (
    <div className={styles.part}>
      <ul aria-label={text('chosen-titles', { count })}>
        {shown.map((title, index) => (
          // Two documents can have the same title, and the list does not change its order.
          // biome-ignore lint/suspicious/noArrayIndexKey: see above
          <li key={index}>
            <bdi>{title}</bdi>
          </li>
        ))}
      </ul>
      {shown.length > 0 && count > shown.length && (
        <p>{text('chosen-more', { count: count - shown.length })}</p>
      )}
    </div>
  );
}

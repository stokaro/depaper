import { ActionButton } from '../../parts/button.tsx';
import { useFocusStays } from '../../parts/focus.ts';
import { CrossIcon } from '../../parts/icons.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useDates } from '../dates.ts';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import styles from './filter-bar.module.css';
import { wordsOf } from './words.ts';

/** The filters of the address that have no menu. The user sees them and can remove them. */
export function OtherFilters({
  filters,
  names,
  onRemove,
}: {
  filters: Filters;
  names: Names;
  onRemove: (name: string) => void;
}) {
  const language = useLanguage();
  const { text } = language;
  const dates = useDates();
  const { ref, ...stays } = useFocusStays();
  const entries = Object.entries(filters);
  if (!entries.length) return null;
  return (
    <ul
      ref={(list) => {
        ref.current = list;
      }}
      {...stays}
      className={styles.others}
      aria-label={text('other-filters')}
    >
      {entries.map(([name, value]) => {
        const label = wordsOf(name, value, { ...language, dates, names });
        return (
          <li key={name}>
            <ActionButton aria-label={text('remove-filter', { name: label })} onPress={() => onRemove(name)}>
              <span className={styles.other} dir="auto">
                {label}
              </span>
              <CrossIcon />
            </ActionButton>
          </li>
        );
      })}
    </ul>
  );
}

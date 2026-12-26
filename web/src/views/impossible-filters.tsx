import { wordsOf } from '../documents/filters/words.ts';
import type { Filters } from '../documents/list-address.ts';
import type { Names } from '../documents/names.ts';
import { ActionButton } from '../parts/button.tsx';
import { Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './views.module.css';

/** Names the filters that a view cannot keep. Nothing can be saved before the user has taken them out. */
export function ImpossibleFilters({
  impossible,
  filters,
  names,
  onRemove,
}: {
  /** From `withoutRule()`. */
  impossible: readonly string[];
  filters: Filters;
  names: Names;
  onRemove: (name: string) => void;
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  if (!impossible.length) return null;
  return (
    <Message kind="info">
      <p>{text('view-cannot-keep', { count: impossible.length })}</p>
      <ul className={styles.list}>
        {impossible.map((name) => {
          const words = wordsOf(name, filters[name] ?? '', { text, dates, names });
          return (
            <li key={name}>
              <span dir="auto">{words}</span>
              <ActionButton
                aria-label={text('view-leave-out-of', { name: words })}
                onPress={() => onRemove(name)}
              >
                {text('view-leave-out')}
              </ActionButton>
            </li>
          );
        })}
      </ul>
    </Message>
  );
}

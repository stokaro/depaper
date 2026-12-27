import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { SearchFilter } from '../parts/search-filter.tsx';
import { type Option, SelectField } from '../parts/select-field.tsx';
import { useLanguage } from '../text/language.tsx';
import { hasFilters, parametersOf, type SearchPlace, searchPlaces, type TaskFilters } from './address.ts';
import { countsQuery } from './requests.ts';
import styles from './tasks-page.module.css';
import { sourceText, taskSources, taskTypes, typeText } from './words.ts';

/** The field needs an ID for "no filter" too, and no name of the API has a dot. */
const every = '.';

const placeNames = {
  name: 'tasks-in-name',
  result: 'tasks-in-result',
  id: 'tasks-in-number',
} as const satisfies Record<SearchPlace, string>;

/** Narrows the list. A choice that would find nothing is there, and nobody can take it. */
export function TaskFilterFields({
  filters,
  folded,
  pause,
  onChange,
}: {
  filters: TaskFilters;
  folded: boolean;
  /** Milliseconds until the numbers behind the choices load again, or false. */
  pause: number | false;
  onChange: (changes: Partial<TaskFilters>) => void;
}) {
  const language = useLanguage();
  const { text } = language;
  const [reset, setReset] = useState(0);
  const again = { enabled: !folded, refetchInterval: pause };
  // A menu counts with all other filters, but not with its own.
  const ofTypes = useQuery({ ...countsQuery(parametersOf({ ...filters, type: undefined })), ...again });
  const ofSources = useQuery({ ...countsQuery(parametersOf({ ...filters, source: undefined })), ...again });
  const options = (
    known: readonly string[],
    counts: Readonly<Record<string, number>> | undefined,
    value: string | undefined,
    nameOf: (id: string) => string,
  ): Option<string>[] => {
    const others = [...Object.keys(counts ?? {}), ...(value ? [value] : [])];
    return [...new Set([...known, ...others])].map((id) => ({
      id,
      label: nameOf(id),
      isDisabled: !!counts && !counts[id] && id !== value,
    }));
  };
  const menu = (all: string, entries: Option<string>[]) => [
    { title: '', options: [{ id: every, label: all }, ...entries] },
  ];
  const chosen = (id: string) => (id === every ? undefined : id);
  return (
    <div className={styles.filters}>
      <div className={styles.menu}>
        <SelectField
          label={text('tasks-filter-type')}
          value={filters.type ?? every}
          onChange={(id) => onChange({ type: chosen(id) })}
          groups={menu(
            text('tasks-every-type'),
            options(taskTypes, ofTypes.data?.task_types, filters.type, (type) => typeText(language, type)),
          )}
        />
      </div>
      <div className={styles.menu}>
        <SelectField
          label={text('tasks-filter-source')}
          value={filters.source ?? every}
          onChange={(id) => onChange({ source: chosen(id) })}
          groups={menu(
            text('tasks-every-source'),
            options(taskSources, ofSources.data?.trigger_sources, filters.source, (source) =>
              sourceText(language, source),
            ),
          )}
        />
      </div>
      <div className={styles.menu}>
        <SelectField<SearchPlace>
          label={text('tasks-search-in')}
          value={filters.place}
          onChange={(place) => onChange({ place })}
          groups={[{ title: '', options: searchPlaces.map((id) => ({ id, label: text(placeNames[id]) })) }]}
        />
      </div>
      <SearchFilter
        key={reset}
        label={text('tasks-search')}
        className={styles.search}
        value={filters.text}
        least={3}
        onChange={(words) => onChange({ text: words })}
      />
      <ActionButton
        isDisabled={!hasFilters(filters)}
        onPress={() => {
          // Also discard text that the search field has yet to put in the address.
          setReset((count) => count + 1);
          onChange({ type: undefined, source: undefined, text: '', place: 'name' });
        }}
      >
        {text('tasks-no-filters')}
      </ActionButton>
    </div>
  );
}

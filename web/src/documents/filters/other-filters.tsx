import { ActionButton } from '../../parts/button.tsx';
import { useFocusStays } from '../../parts/focus.ts';
import { CrossIcon } from '../../parts/icons.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import { type Dates, useDates } from '../dates.ts';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import styles from './filter-bar.module.css';

const dateFields = {
  created: 'column-created',
  added: 'column-added',
  modified: 'column-modified',
} as const satisfies Record<string, MessageId>;

const dateTests = {
  year: 'filter-year',
  date__gt: 'filter-after',
  date__gte: 'filter-from',
  date__lt: 'filter-before',
  date__lte: 'filter-until',
} as const satisfies Record<string, MessageId>;

type Text = ReturnType<typeof useLanguage>['text'];

const isDay = (value: string) => /^\d{4}-\d\d-\d\d$/.test(value) && !Number.isNaN(Date.parse(value));

/** Says in words what a parameter means. The name of the parameter is the last resort. */
function describe(name: string, value: string, text: Text, dates: Dates, names: Names): string {
  const [, field, test] = /^(created|added|modified)__(.+)$/.exec(name) ?? [];
  if (field && test && Object.hasOwn(dateTests, test) && (test === 'year' || isDay(value))) {
    const date = test === 'year' ? value : dates.day(value);
    const label = text(dateFields[field as keyof typeof dateFields]);
    return text(dateTests[test as keyof typeof dateTests], { field: label, date });
  }
  if (name === 'owner__id' || name === 'owner__id__in' || name === 'owner__id__none') {
    const owners = value.split(',').map((id) => names.owner?.get(Number(id))?.name ?? `ID ${id.trim()}`);
    return text(name === 'owner__id__none' ? 'filter-not-owner' : 'filter-owner', {
      names: owners.join(', '),
    });
  }
  if (name === 'owner__isnull') return text(value === 'true' ? 'filter-no-owner' : 'filter-any-owner');
  if (name === 'is_in_inbox') return text(value === 'true' ? 'filter-inbox' : 'filter-not-inbox');
  if (name === 'is_tagged') return text('filter-tagged');
  return `${name} = ${value}`;
}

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
  const { text } = useLanguage();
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
        const label = describe(name, value, text, dates, names);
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

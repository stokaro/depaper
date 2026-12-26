import { useState } from 'react';
import { useIsHere } from '../../parts/here.ts';
import { LaterPart } from '../../parts/later-part.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import type { Filters } from '../list-address.ts';
import { type DateChoice, isActive, readDate, removeDates } from './dates.ts';
import type { ChangeFilters } from './filter-bar.tsx';
import { FieldsPopover, MenuFrame } from './menu-frame.tsx';
import { type DateName, dateNames, type PeriodName } from './query.ts';

const loadPanel = async () => (await import('./date-panel.tsx')).DatePanel;

export const dateLabels = {
  created: 'column-created',
  added: 'column-added',
} as const satisfies Record<DateName, MessageId>;

export const periodLabels = {
  today: 'period-today',
  yesterday: 'period-yesterday',
  'last-week': 'period-last-week',
  'last-month': 'period-last-month',
  'last-quarter': 'period-last-quarter',
  'last-year': 'period-last-year',
  'this-month': 'period-this-month',
  'this-year': 'period-this-year',
  'previous-week': 'period-previous-week',
  'previous-month': 'period-previous-month',
  'previous-quarter': 'period-previous-quarter',
  'previous-year': 'period-previous-year',
} as const satisfies Record<PeriodName, MessageId>;

/** Two equal parts, for the date of the document and for the date of its import (#149). */
export function DateMenu({
  filters,
  onChange,
  path,
}: {
  filters: Filters;
  onChange: ChangeFilters;
  path: string;
}) {
  const { text } = useLanguage();
  const { day } = useFormats();
  const [isOpen, setOpen] = useState(false);
  const isHere = useIsHere(path, false);
  const used = dateNames
    .map((date) => ({ date, choice: readDate(filters, date).choice }))
    .filter(({ choice }) => isActive(choice));
  const wordsOf = ({ period, from, to }: DateChoice) => {
    if (period) return text(periodLabels[period]);
    if (from && to) return from === to ? day(from) : text('day-range', { from: day(from), to: day(to) });
    return from ? text('days-from', { from: day(from) }) : text('days-until', { to: day(to ?? '') });
  };
  const says = () => {
    const [only] = used;
    const hasBoth = only?.choice.period && (only.choice.from || only.choice.to);
    if (!only || used.length > 1 || hasBoth) return used.length ? '2' : undefined;
    const words = wordsOf(only.choice);
    return only.date === 'added' ? text('filter-is', { field: text('column-added'), value: words }) : words;
  };
  const label = text('filter-dates');
  return (
    <MenuFrame
      label={label}
      says={says()}
      isActive={used.length > 0}
      isOpen={isOpen}
      onOpenChange={setOpen}
      onClear={() => onChange(...removeDates(filters))}
    >
      <FieldsPopover label={text('filter-of', { name: label })}>
        <LaterPart
          load={loadPanel}
          filters={filters}
          // A day that was typed right before the menu closes counts, but not on another page.
          onChange={(...change: Parameters<ChangeFilters>) => isHere() && onChange(...change)}
        />
      </FieldsPopover>
    </MenuFrame>
  );
}

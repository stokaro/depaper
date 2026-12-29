import { useEffect, useEffectEvent, useState } from 'react';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { DateField } from '../../parts/date-field.tsx';
import { CrossIcon } from '../../parts/icons.tsx';
import { Message } from '../../parts/message.tsx';
import { SelectField } from '../../parts/select-field.tsx';
import { isUnclear, type Unclear } from '../../parts/unclear.ts';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import type { Filters } from '../list-address.ts';
import { useBrowserDay, useServerDay, useServerZone } from '../server-day.ts';
import { dateLabels, periodLabels } from './date-menu.tsx';
import styles from './date-panel.module.css';
import { chooseDays, choosePeriod, readDate } from './dates.ts';
import { daysFor } from './days.ts';
import type { ChangeFilters } from './filter-bar.tsx';
import { type DateName, dateNames, type PeriodName } from './query.ts';

/** Milliseconds after the last key, until the list follows. */
const patience = 500;

interface PanelProps {
  filters: Filters;
  onChange: ChangeFilters;
}

export function DatePanel(props: PanelProps) {
  const { text } = useLanguage();
  const { day } = useFormats();
  const zone = useServerZone();
  const [there, here] = [useServerDay(), useBrowserDay()];
  return (
    <>
      <div className={styles.parts}>
        {dateNames.map((date) => (
          <DatePart key={date} {...props} date={date} today={there} zone={zone} />
        ))}
      </div>
      {props.filters.more_like_id && <Message kind="info">{text('similar-dates')}</Message>}
      {zone && there !== here && (
        <Message kind="info">{text('days-of-server', { zone, date: day(there) })}</Message>
      )}
    </>
  );
}

const anyTime = 'any';

function DatePart({
  filters,
  onChange,
  date,
  today,
  zone,
}: PanelProps & { date: DateName; today: string; zone: string | undefined }) {
  const { text } = useLanguage();
  const { day, time } = useFormats();
  const {
    choice: { period, from, to },
  } = readDate(filters, date);
  const daysIn = (name: PeriodName) => {
    const days = daysFor(date, name, today, zone);
    if (days.since) return text('days-since', { time: time(days.since.toAbsoluteString()) });
    return days.from === days.to
      ? day(days.from)
      : text('day-range', { from: day(days.from), to: day(days.to) });
  };
  const options = [
    { id: anyTime, label: text('period-any') },
    ...(Object.keys(periodLabels) as PeriodName[]).map((id) => ({
      id,
      label: text(periodLabels[id]),
      note: daysIn(id),
    })),
  ] satisfies { id: PeriodName | typeof anyTime; label: string; note?: string }[];
  const setDay = (days: { from?: string | undefined; to?: string | undefined }, isTyping: boolean) =>
    onChange(...chooseDays(filters, date, { from, to, ...days }), isTyping);
  const hasDays = from !== undefined || to !== undefined;
  return (
    <fieldset className={styles.part}>
      <legend>{text(dateLabels[date])}</legend>
      {!filters.more_like_id && (
        <SelectField<PeriodName | typeof anyTime>
          label={text('period')}
          value={period ?? anyTime}
          onChange={(next) => onChange(...choosePeriod(filters, date, next === anyTime ? undefined : next))}
          groups={[{ title: '', options }]}
          hint={period && daysIn(period)}
        />
      )}
      {period && hasDays && <Message kind="info">{text('period-and-days')}</Message>}
      <DayField
        label={text('day-from')}
        day={from}
        today={today}
        onDay={(next, isTyping) => setDay({ from: next }, isTyping)}
      />
      <DayField
        label={text('day-to')}
        day={to}
        today={today}
        onDay={(next, isTyping) => setDay({ to: next }, isTyping)}
        error={from && to && from > to ? text('days-turned') : undefined}
      />
    </fieldset>
  );
}

/** One end of a range. A typed day applies when the user makes a pause, and a chosen one at once. */
function DayField({
  label,
  day,
  today,
  onDay,
  error,
}: {
  label: string;
  day: string | undefined;
  today: string;
  onDay: (day: string | undefined, isTyping: boolean) => void;
  error?: string | undefined;
}) {
  const { text } = useLanguage();
  const [draft, setDraft] = useState<string | null | Unclear>(day ?? null);
  /** The day of the address that this field has seen last, and the one that it has asked for. */
  const [seen, setSeen] = useState(day);
  const [asked, setAsked] = useState(day);
  if (seen !== day) {
    setSeen(day);
    setAsked(day);
    // Only a change from outside takes the place of what the user is typing.
    if (day !== asked) setDraft(day ?? null);
  }
  const send = (next: string | undefined, isTyping: boolean) => {
    if (next === asked) return;
    setAsked(next);
    onDay(next, isTyping);
  };
  const choose = (next: string | null) => {
    setDraft(next);
    send(next ?? undefined, false);
  };
  // Half a day changes nothing.
  const sendTyped = useEffectEvent(() => isUnclear(draft) || send(draft ?? undefined, true));
  // biome-ignore lint/correctness/useExhaustiveDependencies: each key starts the time again
  useEffect(() => {
    const timer = setTimeout(sendTyped, patience);
    return () => clearTimeout(timer);
  }, [draft]);
  useEffect(() => () => void sendTyped(), []);
  return (
    <div className={styles.day}>
      <DateField isOptional label={label} value={draft} onChange={setDraft} onPicked={choose} error={error} />
      <div className={styles.quick}>
        <ActionButton aria-label={text('day-today', { field: label })} onPress={() => choose(today)}>
          {text('period-today')}
        </ActionButton>
        {draft !== null && (
          <IconButton
            label={text('empty-field', { field: label })}
            icon={<CrossIcon />}
            onPress={() => choose(null)}
          />
        )}
      </div>
    </div>
  );
}

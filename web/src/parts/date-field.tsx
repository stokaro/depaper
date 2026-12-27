import { useState } from 'react';
import {
  Button,
  Dialog,
  DialogTrigger,
  Group,
  Input,
  Label,
  Popover,
  TextField,
} from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import type { DateForm } from '../text/languages.ts';
import { readTyped, writeDate, type Years, years } from '../text/typed-date.ts';
import { useFormats } from '../text/use-formats.ts';
import styles from './fields.module.css';
import { type FieldProps, isEnd, Notes } from './fields.tsx';
import { CalendarIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';
import { LaterPart } from './later-part.tsx';
import { isUnclear, type Unclear } from './unclear.ts';

// Most people type a date, so the calendar comes when somebody opens it.
const loadCalendar = async () => (await import('./month-calendar.tsx')).MonthCalendar;

const useDateLocale = (): string =>
  new Intl.DateTimeFormat(useFormats().dateLocales).resolvedOptions().locale;

type DateProps = {
  limits?: Years;
  /** The user has chosen a day in the calendar, and is not typing. This comes after `onChange`. */
  onPicked?: (day: string) => void;
} & (
  | ({ isOptional?: false } & FieldProps<string | Unclear>)
  /** An empty field means that there is no date. */
  | ({ isOptional: true } & FieldProps<string | null | Unclear>)
);

/**
 * A date without a time zone, stored as YYYY-MM-DD. The user types it in the form of the date language, with
 * any sign or without one. A text that is no complete date comes back as `Unclear`.
 *
 * 03/04 is a different day in different countries. So the date also stands below the field in words, from the
 * moment when it is complete, and the user sees what is going to be saved.
 */
export function DateField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  isOptional = false,
  limits = years,
  onPicked,
}: DateProps) {
  const { text } = useLanguage();
  const { dateForm: formNow, dayInWords } = useFormats();
  const dateLocale = useDateLocale();
  /**
   * What the user is typing, until it is a date and the user leaves the field. Another tab can change the
   * language meanwhile. The text keeps the form of its first sign, so that the next one gives it no new meaning.
   */
  const [typed, setTyped] = useState<{ text: string; form: DateForm }>();
  const dateForm = typed?.text ? typed.form : formNow;
  const [isLeft, setLeft] = useState(true);
  /** The value that this field has seen or reported. Another one comes from outside. */
  const [last, setLast] = useState(value);
  /** The user has typed the value, and not chosen it in the calendar. */
  const [isOwn, setOwn] = useState(false);
  if (value !== last) {
    setLast(value);
    setTyped(undefined);
    setOwn(false);
  }
  const thisYear = new Date().getFullYear();
  const date = isUnclear(value) ? null : value;
  const shown = typed?.text ?? (isUnclear(value) ? value.typed : value ? writeDate(value, dateForm) : '');
  const { noDay, isStrangeYear } = readTyped(shown, dateForm, thisYear, limits);

  const report = (next: string | null | Unclear) => {
    setLast(next);
    // Without a date, an optional field has null, and all others an unclear text.
    if (next !== value) (onChange as (value: string | null | Unclear) => void)(next);
  };
  const type = (next: string) => {
    setTyped({ text: next, form: dateForm });
    setOwn(true);
    setLeft(false);
    const nothing = isOptional && !next.trim() ? null : { typed: next };
    report(readTyped(next, dateForm, thisYear, limits).date ?? nothing);
  };
  /** The whole date takes the place of a short one. */
  const finish = () => {
    setLeft(true);
    if (!isUnclear(value)) setTyped(undefined);
  };

  // The marks of Fluent around the signs would mix up the parts in a line from right to left.
  const form = text('date-form', {
    order: dateForm.slice(0, 3) as 'mdy' | 'dmy' | 'ymd',
    sign: dateForm.slice(3),
  }).replace(/[\u2066-\u2069]/g, '');
  const problem = () => {
    if (!isUnclear(value)) return undefined;
    if (noDay !== undefined) return text('date-no-day', { day: noDay });
    if (isStrangeYear) return text('date-year', { first: String(limits.first), last: String(limits.last) });
    return isLeft ? text('date-incomplete', { form }) : undefined;
  };
  const reason = problem();
  return (
    <TextField
      className={styles.field}
      value={shown}
      onChange={type}
      onBlur={finish}
      onKeyDown={(event) => {
        if (isEnd(event)) finish();
        // React Aria keeps every key here, and the window around the field would stay open.
        if (event.key === 'Escape') event.continuePropagation();
      }}
      inputMode="numeric"
      isInvalid={!!(error || reason)}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <Group className={styles.input}>
        {/* The parts of a date keep their order in a language from right to left. */}
        <Input className={styles.date} placeholder={form} autoComplete="off" dir="ltr" />
        {!isReadOnly && (
          <DialogTrigger>
            <Button className={styles.inner} aria-label={text('show-calendar', { field: label })}>
              <CalendarIcon />
            </Button>
            <Popover className={`${styles.popover} ${styles.calendarPopover}`} placement="bottom end">
              <Dialog className={styles.calendar} aria-label={label}>
                {({ close }) => (
                  <LaterPart
                    load={loadCalendar}
                    locale={dateLocale}
                    value={date}
                    onChange={(day) => {
                      setTyped(undefined);
                      setOwn(false);
                      setLeft(true);
                      report(day.toString());
                      onPicked?.(day.toString());
                      close();
                    }}
                  />
                )}
              </Dialog>
            </Popover>
          </DialogTrigger>
        )}
      </Group>
      <Notes
        hint={
          isOwn && date ? (
            <>
              {hint}{' '}
              <bdi role="status" lang={dateLocale}>
                {dayInWords(date)}
              </bdi>
            </>
          ) : (
            hint
          )
        }
        error={error ?? (reason && <span role="status">{reason}</span>)}
      />
    </TextField>
  );
}

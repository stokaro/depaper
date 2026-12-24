import { type CalendarDate, parseDate } from '@internationalized/date';
import { useState } from 'react';
import {
  Button,
  Calendar,
  CalendarCell,
  CalendarGrid,
  Dialog,
  DialogTrigger,
  Group,
  Heading,
  I18nProvider,
  Input,
  Label,
  Popover,
  TextField,
} from 'react-aria-components';
import { directionOf } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import type { DateForm } from '../text/languages.ts';
import { readTyped, writeDate, years } from '../text/typed-date.ts';
import { useFormats } from '../text/use-formats.ts';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { BackIcon, CalendarIcon, ForwardIcon } from './icons.tsx';

const useDateLocale = (): string =>
  new Intl.DateTimeFormat(useFormats().dateLocales).resolvedOptions().locale;

/** The names of the months and days are in the date language, which can be another one than the page has. */
function MonthCalendar({ value, onChange }: { value: string; onChange: (date: CalendarDate) => void }) {
  const { text } = useLanguage();
  const locale = useDateLocale();
  return (
    <I18nProvider locale={locale}>
      <Calendar
        lang={locale}
        dir={directionOf(locale)}
        autoFocus
        defaultValue={value ? parseDate(value) : null}
        onChange={onChange}
      >
        <header>
          <Button slot="previous" className={styles.inner} aria-label={text('previous-month')}>
            <BackIcon />
          </Button>
          <Heading />
          <Button slot="next" className={styles.inner} aria-label={text('next-month')}>
            <ForwardIcon />
          </Button>
        </header>
        <CalendarGrid>{(day) => <CalendarCell date={day} className={styles.day ?? ''} />}</CalendarGrid>
      </Calendar>
    </I18nProvider>
  );
}

/**
 * A date without a time zone, stored as YYYY-MM-DD. The user types it in the form of the date language, with
 * any sign or without one. An empty value means that the text in the field is no complete date.
 *
 * 03/04 is a different day in different countries. So the date also stands below the field in words, from the
 * moment when it is complete, and the user sees what is going to be saved.
 */
export function DateField({ label, value, onChange, error, hint, isReadOnly = false }: FieldProps<string>) {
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
  const shown = typed?.text ?? (value && writeDate(value, dateForm));
  const { noDay, isStrangeYear } = readTyped(shown, dateForm, thisYear);

  const report = (next: string) => {
    setLast(next);
    if (next !== value) onChange(next);
  };
  const type = (next: string) => {
    setTyped({ text: next, form: dateForm });
    setOwn(true);
    setLeft(false);
    report(readTyped(next, dateForm, thisYear).date ?? '');
  };
  /** The whole date takes the place of a short one. */
  const finish = () => {
    setLeft(true);
    if (value) setTyped(undefined);
  };

  // The marks of Fluent around the signs would mix up the parts in a line from right to left.
  const form = text('date-form', {
    order: dateForm.slice(0, 3) as 'mdy' | 'dmy' | 'ymd',
    sign: dateForm.slice(3),
  }).replace(/[\u2066-\u2069]/g, '');
  const problem = () => {
    if (value) return undefined;
    if (noDay !== undefined) return text('date-no-day', { day: noDay });
    if (isStrangeYear) return text('date-year', { first: String(years.first), last: String(years.last) });
    return isLeft ? text('date-incomplete', { form }) : undefined;
  };
  const reason = problem();
  return (
    <TextField
      className={styles.field}
      value={shown}
      onChange={type}
      onBlur={finish}
      onKeyDown={({ key }) => key === 'Enter' && finish()}
      inputMode="numeric"
      isInvalid={!!(error || reason)}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>{label}</Label>
      <Group className={styles.input}>
        {/* The parts of a date keep their order in a language from right to left. */}
        <Input className={styles.date} placeholder={form} autoComplete="off" dir="ltr" />
        {!isReadOnly && (
          <DialogTrigger>
            <Button className={styles.inner} aria-label={text('show-calendar', { field: label })}>
              <CalendarIcon />
            </Button>
            <Popover className={styles.popover} placement="bottom end">
              <Dialog className={styles.calendar} aria-label={label}>
                {({ close }) => (
                  <MonthCalendar
                    value={value}
                    onChange={(date) => {
                      setTyped(undefined);
                      setOwn(false);
                      setLeft(true);
                      report(date.toString());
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
          isOwn && value ? (
            <>
              {hint}{' '}
              <bdi role="status" lang={dateLocale}>
                {dayInWords(value)}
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

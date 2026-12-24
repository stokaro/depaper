import { type CalendarDate, parseDate } from '@internationalized/date';
import { Button, Calendar, CalendarCell, CalendarGrid, Heading, I18nProvider } from 'react-aria-components';
import { directionOf } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { BackIcon, ForwardIcon } from './icons.tsx';

/** The names of the months and days are in the date language, which can be another one than the page has. */
export function MonthCalendar({
  locale,
  value,
  onChange,
}: {
  locale: string;
  value: string | null;
  onChange: (date: CalendarDate) => void;
}) {
  const { text } = useLanguage();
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

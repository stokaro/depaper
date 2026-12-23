import { CalendarDate } from '@internationalized/date';
import {
  type ContextType,
  type FocusEvent,
  useContext,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from 'react';
import {
  Button,
  Calendar,
  CalendarCell,
  CalendarGrid,
  DateFieldStateContext,
  DateInput,
  DatePicker,
  DateSegment,
  Dialog,
  Group,
  Heading,
  Label,
  Popover,
} from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { BackIcon, CalendarIcon, ForwardIcon } from './icons.tsx';
import { hasDay, readDate, yearOf } from './whole-date.ts';

type State = NonNullable<ContextType<typeof DateFieldStateContext>>;

/** What the field shows. A part is missing until the user has typed it. */
function partsOf({ segments }: State) {
  const read = (type: 'year' | 'month' | 'day') =>
    segments.find((segment) => segment.type === type)?.value ?? undefined;
  return { year: read('year'), month: read('month'), day: read('day') };
}

/** Only the parts know what stands in the field, because React Aria reports nothing when one of them is empty. */
function Parts({ onChange }: { onChange: (state: State) => void }) {
  const state = useContext(DateFieldStateContext);
  const { year, month, day } = state ? partsOf(state) : {};
  const report = useEffectEvent(() => state && onChange(state));
  // biome-ignore lint/correctness/useExhaustiveDependencies: each new part counts
  useEffect(() => {
    report();
  }, [year, month, day]);
  return null;
}

const isYear = (target: EventTarget | null) =>
  target instanceof Element && target.closest('[data-type="year"]') !== null;

/**
 * A date without a time zone, stored as YYYY-MM-DD. An empty text means that the date in the field is not
 * complete. React Aria takes the "2" of "2026" for the year 2. So this field looks at the parts itself, and
 * only a whole date becomes the value.
 */
export function DateField({ label, value, onChange, error, hint, isReadOnly = false }: FieldProps<string>) {
  const { text } = useLanguage();
  const [date, setDate] = useState(() => readDate(value));
  /** The value that this field has seen or reported. Another one comes from outside. */
  const [last, setLast] = useState(value);
  /** The year that was there before. It is right, also when it has less than four digits. */
  const [knownYear, setKnownYear] = useState(date?.year);
  /** The user has left the date without a part. */
  const [isLeft, setLeft] = useState(value === '');
  /** The user has typed this day, and the month does not have it. */
  const [noDay, setNoDay] = useState<number>();
  if (value !== last) {
    const next = readDate(value);
    setLast(value);
    setDate(next);
    if (next) setKnownYear(next.year);
    setLeft(value === '');
    setNoDay(undefined);
  }

  const box = useRef<HTMLDivElement>(null);
  const state = useRef<State>(undefined);
  /** The digits that the user has typed for the year. The field shows "04" as "4". */
  const typed = useRef('');
  const clearsDay = useRef(false);
  useEffect(() => {
    const note = ({ target, data }: InputEvent) => {
      if (!isYear(target)) return;
      const before = typed.current.length < 4 ? typed.current : '';
      typed.current = data && /^\d+$/.test(data) ? before + data : '';
    };
    const { current } = box;
    // React has no event for this that comes when the field handles the key itself.
    current?.addEventListener('beforeinput', note, true);
    return () => current?.removeEventListener('beforeinput', note, true);
  }, []);

  /** The digits of the year, or nothing for a year that was there before. */
  const digitsOf = (year: number) => {
    const isTyped = typed.current !== '' && Number(typed.current) === year;
    if (isTyped) return typed.current;
    return year === knownYear ? undefined : String(year);
  };

  const look = (now: State) => {
    state.current = now;
    if (clearsDay.current) {
      clearsDay.current = false;
      now.clearSegment('day');
      return;
    }
    const { year, month, day } = partsOf(now);
    if (day !== undefined) setNoDay(undefined);
    let next = '';
    if (year !== undefined && month !== undefined && day !== undefined) {
      const digits = digitsOf(year);
      const isWhole = digits === undefined || (digits.length === 4 && year >= 100);
      if (isWhole && hasDay(year, month, day)) next = new CalendarDate(year, month, day).toString();
    }
    if (next) {
      setKnownYear(year);
      setLeft(false);
    }
    if (next === value) return;
    setLast(next);
    onChange(next);
  };

  /** The user sees what the two digits of the year mean before anything is saved. */
  const leave = ({ currentTarget, relatedTarget }: FocusEvent) => {
    if (currentTarget.contains(relatedTarget) || !state.current || isReadOnly) return;
    const { year, month, day } = partsOf(state.current);
    if (year === undefined || month === undefined || day === undefined) return setLeft(true);
    const digits = digitsOf(year);
    const whole = digits === undefined ? year : yearOf(digits, new Date().getFullYear());
    if (whole === undefined) return setLeft(true);
    if (hasDay(whole, month, day)) {
      if (whole !== year) setDate(new CalendarDate(whole, month, day));
      return;
    }
    // React Aria would take the last day of the month. Nobody has typed that one.
    clearsDay.current = true;
    setDate(new CalendarDate(whole, month, 1));
    setNoDay(day);
  };

  const problem = () => {
    if (value !== '') return undefined;
    if (noDay !== undefined) return text('date-no-day', { day: noDay });
    return isLeft ? text('date-incomplete') : undefined;
  };
  const reason = problem();
  return (
    <DatePicker
      className={styles.field}
      value={date}
      onChange={setDate}
      isInvalid={!!(error || reason)}
      isReadOnly={isReadOnly}
      shouldForceLeadingZeros
    >
      <Label className={styles.label}>{label}</Label>
      <Group className={styles.input}>
        {/* biome-ignore lint/a11y/noStaticElementInteractions: it only looks at what happens to the parts */}
        <div
          ref={box}
          className={styles.typed}
          onBlur={leave}
          onFocus={({ target }) => {
            if (isYear(target)) typed.current = '';
          }}
        >
          <DateInput className={styles.date}>
            {(segment) => (
              <>
                <DateSegment segment={segment} className={styles.segment ?? ''} />
                {segment.type === 'year' && <Parts onChange={look} />}
              </>
            )}
          </DateInput>
        </div>
        {!isReadOnly && (
          <Button className={styles.inner} aria-label={text('show-calendar')}>
            <CalendarIcon />
          </Button>
        )}
      </Group>
      <Notes hint={hint} error={error ?? (reason && <span role="status">{reason}</span>)} />
      <Popover className={styles.popover}>
        <Dialog className={styles.calendar}>
          <Calendar>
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
        </Dialog>
      </Popover>
    </DatePicker>
  );
}

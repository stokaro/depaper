import { Input, Label, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { numberSigns, plainNumber, readNumber, writeNumber } from '../text/typed-number.ts';
import styles from './fields.module.css';
import { type FieldProps, isEnd, Notes } from './fields.tsx';
import { LabelText } from './label-text.tsx';
import { isUnclear, type Unclear, useOwnText } from './unclear.ts';

/** The numbers that the server can store. */
const limits = { first: -2_147_483_648, last: 2_147_483_647 };

/** A computer keeps no more digits of a number, and it would change the others without a word. */
const mostDigits = 15;

/** The keyboard for numbers has no minus on an iPhone. */
export const numberKeyboard = (): 'text' | 'numeric' =>
  /iPhone/.test(navigator.userAgent) ? 'text' : 'numeric';

type Problem = 'number-unclear' | 'number-whole' | 'number-range' | 'number-digits';

/** A number with the signs of the language. A text that is none comes back as `Unclear`. */
export function NumberField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  isWhole = false,
}: FieldProps<number | null | Unclear> & { isWhole?: boolean }) {
  const { text, formats } = useLanguage();
  const signs = numberSigns(formats);
  const look = (typed: string): { number?: number; problem?: Problem } => {
    const read = readNumber(typed, signs);
    if (read === undefined) return { problem: 'number-unclear' };
    const number = Number(read);
    if (isWhole && !Number.isInteger(number)) return { problem: 'number-whole' };
    if (isWhole && (number < limits.first || number > limits.last)) return { problem: 'number-range' };
    const digits = read.replace(/\D/g, '').replace(/^0+/, '');
    return digits.length > mostDigits ? { problem: 'number-digits' } : { number };
  };
  const { typed, isWrong, type, finish } = useOwnText(value, onChange);
  const write = (number: number) => writeNumber(plainNumber(number), signs);
  const shown = typed ?? (isUnclear(value) ? value.typed : value === null ? '' : write(value));
  const reason = () => {
    const { problem } = isWrong ? look(shown) : {};
    if (problem === 'number-range') {
      return text(problem, { first: write(limits.first), last: write(limits.last) });
    }
    if (problem === 'number-digits') return text(problem, { count: mostDigits });
    if (problem === 'number-unclear') return text(problem, { example: write(isWhole ? 1234 : 1234.5) });
    return problem && text(problem);
  };
  const wrong = reason();
  return (
    <TextField
      className={styles.field}
      value={shown}
      onChange={(next) => type(next, next.trim() ? (look(next).number ?? { typed: next }) : null)}
      onBlur={finish}
      onKeyDown={(event) => isEnd(event) && finish()}
      inputMode={numberKeyboard()}
      isInvalid={!!(error || wrong)}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <Input className={`${styles.input} ${styles.number}`} autoComplete="off" dir="ltr" />
      <Notes hint={hint} error={error ?? (wrong && <span role="status">{wrong}</span>)} />
    </TextField>
  );
}

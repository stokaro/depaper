import { useState } from 'react';
import { Input, Label, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { currencyOf, isCurrency, readAmount, readTypedAmount, writeAmount } from '../text/money.ts';
import { numberSigns, writeNumber } from '../text/typed-number.ts';
import styles from './fields.module.css';
import { type FieldProps, isEnd, Notes } from './fields.tsx';
import { LabelText } from './label-text.tsx';
import { numberKeyboard } from './number-field.tsx';
import { isUnclear, type Unclear, useOwnText } from './unclear.ts';

/** The currency and the number of an entry. The text of an unclear one has a space between them. */
function partsOf(value: string | Unclear | null): { currency: string; number: string } | undefined {
  if (value === null) return undefined;
  if (!isUnclear(value)) return readAmount(value);
  const place = value.typed.indexOf(' ');
  return { currency: value.typed.slice(0, place), number: value.typed.slice(place + 1) };
}

/**
 * An amount of money, stored as `EUR99.90`. Without an amount there is no value, whatever the currency is. A
 * text that is no amount comes back as `Unclear`.
 */
export function MoneyField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  currency: usual,
}: FieldProps<string | null | Unclear> & {
  /** The currency of a new amount. Without one, it is that of the language. */
  currency?: string | undefined;
}) {
  const { text, formats, code } = useLanguage();
  const signs = numberSigns(formats);
  const own = useOwnText(value, onChange);
  const stored = partsOf(value);
  /** The user can choose the currency before the amount. */
  const [chosen, setChosen] = useState<string>();
  const start = usual && isCurrency(usual) ? usual : currencyOf(code);
  const currency = stored?.currency ?? chosen ?? start;
  const written = stored && (isUnclear(value) ? stored.number : writeNumber(stored.number, signs));
  const amount = own.typed ?? written ?? '';

  const entryOf = (currency: string, amount: string): string | Unclear | null => {
    if (!amount.trim()) return null;
    const { number } = readTypedAmount(amount, signs);
    const isClear = number !== undefined && isCurrency(currency);
    return isClear ? writeAmount({ currency, number }) : { typed: `${currency} ${amount}` };
  };
  const changeCurrency = (typed: string) => {
    const next = typed
      .replace(/[^a-z]/gi, '')
      .slice(0, 3)
      .toUpperCase();
    setChosen(next);
    own.report(entryOf(next, amount));
  };

  const reason = () => {
    if (!own.isWrong) return undefined;
    const { number, isTooExact } = readTypedAmount(amount, signs);
    if (isTooExact) return text('money-decimals');
    return number
      ? text('money-currency')
      : text('number-unclear', { example: writeNumber('1234.50', signs) });
  };
  const wrong = reason();
  const isWrongCurrency = !!wrong && !isCurrency(currency);
  return (
    <TextField
      className={styles.field}
      value={amount}
      onChange={(next) => {
        // The currency stays in the field when the amount goes away.
        setChosen(currency);
        own.type(next, entryOf(currency, next));
      }}
      onBlur={own.finish}
      onKeyDown={(event) => isEnd(event) && own.finish()}
      inputMode={numberKeyboard()}
      isInvalid={!!(error || wrong)}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <div className={styles.money}>
        <input
          className={`${styles.input} ${styles.currency}`}
          aria-label={text('money-currency-of', { field: label })}
          aria-invalid={isWrongCurrency || undefined}
          value={currency}
          onChange={({ target }) => changeCurrency(target.value)}
          readOnly={isReadOnly}
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          dir="ltr"
        />
        <Input className={`${styles.input} ${styles.number}`} autoComplete="off" dir="ltr" data-main />
      </div>
      <Notes hint={hint} error={error ?? (wrong && <span role="status">{wrong}</span>)} />
    </TextField>
  );
}

import { useState } from 'react';
import { Input, Label, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import {
  currencyOf,
  isCurrency,
  readAmount,
  readTypedAmount,
  typedCurrency,
  writeAmount,
} from '../text/money.ts';
import { numberSigns, writeNumber } from '../text/typed-number.ts';
import styles from './fields.module.css';
import { type FieldProps, isEnd, Notes } from './fields.tsx';
import { LabelText } from './label-text.tsx';
import { numberKeyboard } from './number-field.tsx';
import { isUnclear, type Unclear, useOwnText } from './unclear.ts';

/**
 * An amount of money, stored as `EUR99.90`. Without an amount there is no value, whatever the currency is. A
 * text that is no amount comes back as `Unclear`. A stored text in an unknown form, for example from an old
 * installation, stands in the field as it is.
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
  const amountNow = value === null || isUnclear(value) ? undefined : readAmount(value);
  const strange = value !== null && !isUnclear(value) && !amountNow ? value : undefined;
  /** The user can choose the currency before the amount. */
  const [chosen, setChosen] = useState<string>();
  const start = usual && isCurrency(usual) ? usual : currencyOf(code);
  const ofValue = isUnclear(value) ? value.currency : strange === undefined ? amountNow?.currency : '';
  const currency = ofValue ?? chosen ?? start;
  const written = isUnclear(value) ? value.typed : amountNow && writeNumber(amountNow.number, signs);
  const amount = own.typed ?? written ?? strange ?? '';

  const entryOf = (typedCode: string, amount: string): string | Unclear | null => {
    const currency = typedCode.trim();
    const isRight = isCurrency(currency);
    if (!amount.trim() && (isRight || !currency)) return null;
    const { number } = readTypedAmount(amount, signs);
    const isClear = isRight && number !== undefined;
    return isClear ? writeAmount({ currency, number }) : { typed: amount, currency: typedCode };
  };
  const changeCurrency = (typed: string) => {
    const next = typedCurrency(typed);
    setChosen(next);
    own.type(amount, entryOf(next, amount));
  };

  const isWrongCurrency = own.isWrong && !isCurrency(currency.trim());
  const reason = () => {
    if (!own.isWrong) return undefined;
    const { number, isTooExact } = readTypedAmount(amount, signs);
    if (isTooExact) return text('money-decimals');
    return isWrongCurrency && (number || !amount.trim())
      ? text('money-currency')
      : text('number-unclear', { example: writeNumber('1234.50', signs) });
  };
  const wrong = reason();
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
          onBlur={own.finish}
          onKeyDown={(event) => isEnd(event) && own.finish()}
          readOnly={isReadOnly}
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          dir="ltr"
        />
        <Input className={`${styles.input} ${styles.number}`} autoComplete="off" dir="ltr" data-main />
      </div>
      <Notes
        hint={strange === undefined ? hint : text('money-unreadable')}
        error={error ?? (wrong && <span role="status">{wrong}</span>)}
      />
    </TextField>
  );
}

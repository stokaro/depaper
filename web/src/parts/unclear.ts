import { useState } from 'react';

/**
 * What a user has typed into a field and what is no value yet, for example a half of a date. A form keeps it
 * like a value, so that the text is still there when the field comes back, and it never saves it.
 */
export interface Unclear {
  readonly typed: string;
  /** The text of the small field for the currency, in front of an amount. */
  readonly currency?: string;
}

export const isUnclear = (value: unknown): value is Unclear =>
  typeof value === 'object' && value !== null && 'typed' in value;

/**
 * For a field whose text must be read before it is a value, for example a number. The text stays as the user
 * has typed it until the user leaves the field. Then the field shows the value in its usual form.
 */
export function useOwnText<Value>(value: Value, onChange: (value: Value) => void) {
  const [typed, setTyped] = useState<string>();
  const [isLeft, setLeft] = useState(true);
  /** The value that this field has seen or reported. Another one comes from outside. */
  const [last, setLast] = useState(value);
  if (value !== last) {
    setLast(value);
    setTyped(undefined);
    setLeft(true);
  }
  const report = (next: Value) => {
    setLast(next);
    if (next !== value) onChange(next);
  };
  return {
    /** The text of the user, or nothing if the field shows its value. */
    typed,
    /** The user believes to be done, so a text without a value is a mistake now. */
    isWrong: isLeft && isUnclear(value),
    report,
    type: (text: string, next: Value) => {
      setTyped(text);
      setLeft(false);
      report(next);
    },
    finish: () => {
      setLeft(true);
      if (!isUnclear(value)) setTyped(undefined);
    },
  };
}

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Button, Label as FieldLabel, Input, SearchField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import fieldStyles from './fields.module.css';
import { CrossIcon } from './icons.tsx';

/** Milliseconds after the last key, until the list follows. */
const patience = 300;

/**
 * Narrows a list by a text. The address has the text, and gets it when the user makes a pause. Enter does it at
 * once.
 */
export function SearchFilter({
  label,
  value,
  onChange,
  least = 1,
  className = '',
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** So many letters are necessary for a search without Enter. */
  least?: number;
  className?: string | undefined;
}) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState(value);
  /** What the address has, or will have in a moment. */
  const reported = useRef(value);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  // Another filter can change the address while this field waits for the next key.
  const change = useRef(onChange);
  useLayoutEffect(() => {
    change.current = onChange;
  }, [onChange]);
  useEffect(() => () => clearTimeout(timer.current), []);
  // The way back in the history changes the address too.
  useEffect(() => {
    if (value === reported.current) return;
    clearTimeout(timer.current);
    reported.current = value;
    setTyped(value);
  }, [value]);
  const report = (next: string) => {
    clearTimeout(timer.current);
    if (next.trim() === reported.current) return;
    reported.current = next.trim();
    change.current(next);
  };
  return (
    <SearchField
      className={`${fieldStyles.field} ${className}`}
      value={typed}
      onChange={(next) => {
        setTyped(next);
        clearTimeout(timer.current);
        // An empty field shows everything at once, also after Escape.
        if (!next) report(next);
        // A text that is too short finds nothing itself, and the result of a longer one before it is wrong.
        else timer.current = setTimeout(() => report(next.trim().length < least ? '' : next), patience);
      }}
      onSubmit={report}
    >
      <FieldLabel className={fieldStyles.label}>{label}</FieldLabel>
      <div className={fieldStyles.input}>
        <Input autoComplete="off" />
        {typed && (
          <Button className={fieldStyles.inner} aria-label={text('empty-field', { field: label })}>
            <CrossIcon />
          </Button>
        )}
      </div>
    </SearchField>
  );
}

import { useEffect, useRef, useState } from 'react';
import { Button, Label as FieldLabel, Input, SearchField } from 'react-aria-components';
import fieldStyles from '../parts/fields.module.css';
import { CrossIcon } from '../parts/icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './labels-page.module.css';

/** Milliseconds after the last key, until the list follows. */
const patience = 300;

/** Narrows a list by a part of the name. The address has the name, and gets it when the user makes a pause. */
export function NameFilter({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState(value);
  /** What the address has, or will have in a moment. */
  const reported = useRef(value);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  // The way back in the history changes the address too.
  useEffect(() => {
    if (value === reported.current) return;
    reported.current = value;
    setTyped(value);
  }, [value]);
  const report = (next: string) => {
    clearTimeout(timer.current);
    if (next.trim() === reported.current) return;
    reported.current = next.trim();
    onChange(next);
  };
  return (
    <SearchField
      className={`${fieldStyles.field} ${styles.filter}`}
      value={typed}
      onChange={(next) => {
        setTyped(next);
        clearTimeout(timer.current);
        // An empty field shows everything at once, also after Escape.
        if (!next) report(next);
        else timer.current = setTimeout(() => report(next), patience);
      }}
      onSubmit={report}
    >
      <FieldLabel className={fieldStyles.label}>{text('labels-filter')}</FieldLabel>
      <div className={fieldStyles.input}>
        <Input autoComplete="off" />
        {typed && (
          <Button
            className={fieldStyles.inner}
            aria-label={text('empty-field', { field: text('labels-filter') })}
          >
            <CrossIcon />
          </Button>
        )}
      </div>
    </SearchField>
  );
}

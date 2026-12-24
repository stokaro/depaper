import { Input, Label, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { type FieldProps, Notes } from './fields.tsx';
import { OpenIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';
import { safeLink } from './safe-link.ts';

/** An address, with a control that opens it in a new tab if this is safe. */
export function LinkField({ label, value, onChange, error, hint, isReadOnly = false }: FieldProps<string>) {
  const { text } = useLanguage();
  const address = safeLink(value);
  return (
    <TextField
      className={styles.field}
      value={value}
      onChange={onChange}
      inputMode="url"
      isInvalid={!!error}
      isReadOnly={isReadOnly}
    >
      <Label className={styles.label}>
        <LabelText>{label}</LabelText>
      </Label>
      <div className={styles.input}>
        <Input autoComplete="off" spellCheck="false" dir="ltr" />
        {address && (
          <a
            className={styles.inner}
            href={address}
            target="_blank"
            rel="noreferrer"
            aria-label={text('open-link', { field: label })}
          >
            <OpenIcon />
          </a>
        )}
      </div>
      <Notes hint={hint} error={error} />
    </TextField>
  );
}

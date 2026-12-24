import { useRef } from 'react';
import { Button, Input, Label, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import { longColor, randomColor, readColor } from './color.ts';
import styles from './fields.module.css';
import { type FieldProps, isEnd, Notes } from './fields.tsx';
import { CrossIcon, RandomIcon } from './icons.tsx';
import { LabelText } from './label-text.tsx';
import { isUnclear, type Unclear, useOwnText } from './unclear.ts';

/**
 * A color such as #7722aa, to type, to pick or by chance. Empty means no color. A text that is none comes back
 * as `Unclear`.
 */
export function ColorField({
  label,
  value,
  onChange,
  error,
  hint,
  isReadOnly = false,
  standard,
}: FieldProps<string | Unclear> & {
  /** What counts without a color. The palette begins with it. */
  standard: string;
}) {
  const { text } = useLanguage();
  const field = useRef<HTMLDivElement>(null);
  const { typed, isWrong, type, finish } = useOwnText(value, onChange);
  const shown = typed ?? (isUnclear(value) ? value.typed : value);
  const end = () => {
    const color = longColor(shown);
    if (color) type(color, color);
    finish();
  };
  const wrong = isWrong ? text('color-unclear', { example: standard }) : undefined;
  return (
    <div className={styles.colorLine}>
      <TextField
        ref={field}
        className={styles.field}
        value={shown}
        onChange={(next) => type(next, readColor(next))}
        onBlur={end}
        onKeyDown={(event) => isEnd(event) && end()}
        isInvalid={!!(error || wrong)}
        isReadOnly={isReadOnly}
      >
        <Label className={styles.label}>
          <LabelText>{label}</LabelText>
        </Label>
        <div className={styles.input}>
          <input
            type="color"
            className={styles.palette}
            aria-label={text('color-pick', { field: label })}
            value={isUnclear(value) || !value ? standard : value}
            onChange={({ target }) => onChange(target.value)}
            disabled={isReadOnly}
          />
          <Input autoComplete="off" spellCheck="false" dir="ltr" data-main />
          {!isReadOnly && value !== '' && (
            <Button
              className={styles.inner}
              aria-label={text('empty-field', { field: label })}
              onPress={() => {
                // The button goes away with the value.
                field.current?.querySelector<HTMLElement>('[data-main]')?.focus();
                onChange('');
              }}
            >
              <CrossIcon />
            </Button>
          )}
        </div>
        <Notes hint={hint} error={error ?? (wrong && <span role="status">{wrong}</span>)} />
      </TextField>
      {!isReadOnly && (
        <IconButton
          label={text('color-random')}
          icon={<RandomIcon />}
          onPress={() => onChange(randomColor())}
        />
      )}
    </div>
  );
}

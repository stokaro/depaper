import { CheckboxField } from 'react-aria-components';
import { RowBox } from '../parts/check-field.tsx';
import styles from './right-check.module.css';

/**
 * One box in the table of the rights. A narrow window has no room for titles, so there the word stands beside the
 * box. It is not in `check-field.tsx`, because each list would load it from there.
 */
export const RightCheck = ({
  label,
  word,
  value,
  onChange,
  isReadOnly,
  describedBy,
}: {
  /** The complete name, with the one of the row. */
  label: string;
  /** The title of the column. */
  word: string;
  /** `some` is for a box that stands for several ones. */
  value: 'all' | 'some' | 'none';
  onChange: () => void;
  /** The box shows its state, and a press does nothing. */
  isReadOnly: boolean;
  /** The ID of a text that says why. */
  describedBy: string | undefined;
}) => (
  <CheckboxField
    aria-label={label}
    {...(describedBy && { 'aria-describedby': describedBy })}
    isSelected={value === 'all'}
    isIndeterminate={value === 'some'}
    isReadOnly={isReadOnly}
    onChange={onChange}
  >
    <RowBox className={styles.button}>
      <span className={styles.word} aria-hidden="true">
        {word}
      </span>
    </RowBox>
  </CheckboxField>
);

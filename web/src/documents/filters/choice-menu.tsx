import { Button, DialogTrigger } from 'react-aria-components';
import { IconButton } from '../../parts/button.tsx';
import { CrossIcon, DownIcon } from '../../parts/icons.tsx';
import { useLanguage } from '../../text/language.tsx';
import styles from './choice-menu.module.css';
import { EntryList, type EntryListProps, EntryPopover } from './entry-list.tsx';

/** The chosen entries are the ones of the filter, also those that it excludes. */
export interface ChoiceMenuProps extends Omit<EntryListProps, 'noteOf' | 'onPicked' | 'end' | 'empty'> {
  empty: NonNullable<EntryListProps['empty']>;
  onClear: () => void;
  /** What the button says instead of a number, for example "Any value". */
  summary?: string | undefined;
}

/** A button that opens a list to choose from. The button says what is chosen. */
export function ChoiceMenu({
  isOpen,
  onOpenChange,
  summary,
  onClear,
  ...props
}: ChoiceMenuProps & { isOpen: boolean; onOpenChange: (isOpen: boolean) => void }) {
  const { text } = useLanguage();
  const { label, items, chosen, empty } = props;
  const isActive = chosen.length > 0 || empty.state !== 'free';
  const [first] = chosen;
  const name = chosen.length === 1 && first !== undefined ? items?.get(first)?.name : undefined;
  const says = summary ?? name ?? (chosen.length ? String(chosen.length) : undefined);
  return (
    <div className={styles.menu} data-active={isActive || undefined}>
      <DialogTrigger isOpen={isOpen} onOpenChange={onOpenChange}>
        <Button className={styles.button ?? ''}>
          <span>{label}</span>
          {isActive && says && (
            <span className={styles.says} dir="auto">
              {says}
            </span>
          )}
          <DownIcon />
        </Button>
        <EntryPopover label={text('filter-of', { name: label })}>
          <EntryList {...props} onPicked={() => onOpenChange(false)} />
        </EntryPopover>
      </DialogTrigger>
      {isActive && (
        <IconButton label={text('remove-filter', { name: label })} icon={<CrossIcon />} onPress={onClear} />
      )}
    </div>
  );
}

/** Turns the meaning of a choice around. */
export function ChoiceSwitch<Value extends string>({
  label,
  value,
  values,
  onChange,
}: {
  label: string;
  value: Value;
  values: readonly { id: Value; label: string }[];
  onChange: (value: Value) => void;
}) {
  return (
    <fieldset className={styles.switch}>
      <legend className={styles.unseen}>{label}</legend>
      {values.map((one) => (
        <label key={one.id}>
          <input type="radio" name={label} checked={one.id === value} onChange={() => onChange(one.id)} />
          {one.label}
        </label>
      ))}
    </fieldset>
  );
}

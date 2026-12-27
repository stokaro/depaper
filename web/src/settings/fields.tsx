import { type ReactNode, type Ref, useId } from 'react';
import { issueAddress } from '../address.ts';
import { CheckField } from '../parts/check-field.tsx';
import { type Option, SelectField } from '../parts/select-field.tsx';
import type { Preference, PreferenceValue } from '../preferences/table.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './settings-page.module.css';
import { useForm } from './use-settings-form.ts';

/** The preferences whose values fit to `Value`. */
type NameOf<Value> = {
  [Name in Preference]: PreferenceValue<Name> extends Value ? Name : never;
}[Preference];

/** Says that the settings below have no effect yet, with the tasks that change this. */
export function Planned({ tasks }: { tasks: number[] }) {
  const { text } = useLanguage();
  return (
    <p className={styles.planned}>
      {text('settings-planned')}
      {tasks.map((task) => (
        <a key={task} href={issueAddress(task)} target="_blank" rel="noreferrer">
          {text('planned-page-task', { number: String(task) })}
        </a>
      ))}
    </p>
  );
}

/**
 * Settings that belong together. `planned` has the tasks of a function that does not exist yet: the choice is
 * stored for it, and the group says so. Remove it together with the task.
 */
export function Group({
  title,
  planned = [],
  id,
  ref,
  children,
}: {
  title: string;
  planned?: number[];
  /** For an address that leads to this group. */
  id?: string;
  ref?: Ref<HTMLElement>;
  children: ReactNode;
}) {
  const heading = useId();
  return (
    <section
      id={id}
      ref={ref}
      tabIndex={id ? -1 : undefined}
      className={styles.group}
      aria-labelledby={heading}
    >
      <h2 id={heading}>{title}</h2>
      {planned.length > 0 && <Planned tasks={planned} />}
      {children}
    </section>
  );
}

/** A choice between yes and no. */
export function Switch({ name, label, hint = '' }: { name: NameOf<boolean>; label: string; hint?: string }) {
  const { value, change, isReadOnly } = useForm();
  return (
    <CheckField
      label={label}
      hint={hint}
      value={value(name)}
      onChange={(isOn) => change(name, isOn)}
      isReadOnly={isReadOnly}
    />
  );
}

/** One of a few choices. */
export function Pick<Name extends NameOf<string>>({
  name,
  label,
  hint,
  options,
}: {
  name: Name;
  label: string;
  hint?: string;
  options: Option<PreferenceValue<Name>>[];
}) {
  const { value, change, isReadOnly } = useForm();
  return (
    <SelectField
      label={label}
      hint={hint}
      value={value(name)}
      onChange={(next) => change(name, next)}
      groups={[{ title: label, options }]}
      isReadOnly={isReadOnly}
    />
  );
}

/** Things that the user can hide. The preference has the hidden ones, and a box is checked for a visible one. */
export function VisibleList<Name extends 'sidebar.hidden_items' | 'document_details.hidden_fields'>({
  name,
  title,
  hint,
  options,
}: {
  name: Name;
  title: string;
  hint: string;
  options: Option<PreferenceValue<Name>[number]>[];
}) {
  const { value, change, isReadOnly } = useForm();
  const description = useId();
  const hidden: readonly string[] = value(name);
  const show = (id: string, isVisible: boolean) => {
    const others = hidden.filter((one) => one !== id);
    change(name, (isVisible ? others : [...others, id]) as PreferenceValue<Name>);
  };
  return (
    <fieldset className={styles.list} aria-describedby={description}>
      <legend>{title}</legend>
      <div className={styles.boxes}>
        {options.map(({ id, label }) => (
          <CheckField
            key={id}
            label={label}
            value={!hidden.includes(id)}
            onChange={(isVisible) => show(id, isVisible)}
            isReadOnly={isReadOnly}
          />
        ))}
      </div>
      <p id={description} className={styles.hint}>
        {hint}
      </p>
    </fieldset>
  );
}

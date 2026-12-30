import { type ReactNode, useRef } from 'react';
import { configurationHelp } from '../address.ts';
import { ActionButton } from '../parts/button.tsx';
import { GrowingTextField, SecretField, TextInputField } from '../parts/fields.tsx';
import { NumberField } from '../parts/number-field.tsx';
import { SelectField } from '../parts/select-field.tsx';
import type { Unclear } from '../parts/unclear.ts';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './configuration.module.css';
import { type State, stateOf } from './state.ts';
import { type Entry, type Setting, settings } from './table.ts';
import { useForm } from './use-configuration-form.ts';

/** Stands in a list for "nothing is saved". */
const notSet = 'not-set';

/** The words for a value of a setting. */
export function useValueText(): (name: Setting, value: unknown) => string {
  const { text } = useLanguage();
  const { number } = useFormats();
  return (name, value) => {
    const entry: Entry = settings[name];
    if (value === null || value === '') return text(entry.nothing ?? 'config-none');
    if (value === 0 && entry.zero) return text(entry.zero);
    if (typeof value === 'boolean') return text(value ? 'config-on' : 'config-off');
    if (name === 'pages' && typeof value === 'string') return text('config-pages-selection', { value });
    if (typeof value === 'number') return number(value);
    const choice = entry.form === 'choice' ? entry.choices.find(({ id }) => id === value) : undefined;
    if (!choice) return String(value);
    return typeof choice.name === 'string' ? text(choice.name) : choice.name.technical;
  };
}

/** The setting with its value, what counts now, and a way back to "not set". */
export function SettingField({ name }: { name: Setting }) {
  const { text } = useLanguage();
  const { value, change, isReadOnly, stored } = useForm();
  const block = useRef<HTMLDivElement>(null);
  if (!stored) return null;
  const { form, label, hint }: Entry = settings[name];
  const state = stateOf(stored, name);
  const isSet = value(name) !== null;
  const reset = () => {
    change(name, null);
    // The button goes away, and the focus must not.
    block.current?.querySelector<HTMLElement>('input, textarea, button')?.focus();
  };
  return (
    <div ref={block} className={styles.setting} data-setting={name}>
      <Field
        name={name}
        hint={
          <>
            {hint && <span className={styles.line}>{text(hint)}</span>}
            <StateText name={name} state={state} />
          </>
        }
      />
      <div className={styles.below}>
        <a href={configurationHelp(name)} target="_blank" rel="noreferrer" className={styles.variable}>
          <bdi>{state.variable}</bdi>
        </a>
        {/* An empty text and "Not set here" in a list say the same. */}
        {isSet && !isReadOnly && ['number', 'text', 'secret', 'options', 'mapping'].includes(form) && (
          <ActionButton aria-label={text('config-reset-one', { field: text(label) })} onPress={reset}>
            {text('config-reset')}
          </ActionButton>
        )}
      </div>
    </div>
  );
}

/** Which value counts now, and why. All of it belongs to the description of the field. */
function StateText({ name, state }: { name: Setting; state: State }) {
  const { text } = useLanguage();
  const valueText = useValueText();
  const { from, variable, isSetOutside, isWrongOutside, isIgnored } = state;
  const value = valueText(name, state.value);
  const lines: { id: string; words: ReactNode }[] = [];
  const say = (id: string, words: string) => lines.push({ id, words });
  if (name === 'user_args' && from !== 'default') {
    if (from === 'here') say('config-options-here', text('config-options-here'));
    else say('config-options-outside', text('config-options-outside', { variable }));
  } else if (
    state.value === null &&
    (name === 'remote_ocr_api_key' || name === 'remote_ocr_endpoint' || name.startsWith('llm_')) &&
    (from === 'here' || from === 'outside')
  ) {
    if (from === 'here') say('config-hidden-here', text('config-hidden-here'));
    else say('config-hidden-outside', text('config-hidden-outside', { variable }));
  } else if (from === 'here') say('config-now-here', text('config-now-here', { value }));
  else if (from === 'outside') say('config-now-outside', text('config-now-outside', { value, variable }));
  else if (from === 'default') say('config-now-default', text('config-now-default', { value }));
  else if (from === 'options')
    say('config-now-options', text('config-now-options', { value, field: text(settings.user_args.label) }));
  else if (from === 'options-outside')
    say('config-now-options-outside', text('config-now-options-outside', { value }));
  if (isIgnored) say('config-ignored', text('config-ignored'));
  if (isWrongOutside) say('config-outside-wrong', text('config-outside-wrong', { variable }));
  if (isSetOutside && from === 'here') say('config-wins', text('config-wins', { variable }));
  if (isSetOutside && (from === 'options' || from === 'options-outside'))
    say('config-options-win', text('config-options-win', { variable }));
  if (isSetOutside && !from) say('config-set-outside', text('config-set-outside', { variable }));
  return lines.map(({ id, words }) => (
    <span key={id} className={`${styles.line} ${styles.state}`}>
      {words}
    </span>
  ));
}

function Field({ name, hint }: { name: Setting; hint: ReactNode }) {
  const { text } = useLanguage();
  const valueText = useValueText();
  const form = useForm();
  const entry: Entry = settings[name];
  const value = form.value(name);
  const common = {
    label: text(entry.label),
    hint,
    error: form.reason(name),
    isReadOnly: form.isReadOnly,
  };
  const change = (next: unknown) => form.change(name, next === '' ? null : next);
  const pick = (choices: { id: string; label: string }[], shown: string | null, onPick: typeof change) => (
    <SelectField
      {...common}
      value={shown ?? notSet}
      onChange={(id) => onPick(id === notSet ? null : id)}
      groups={[{ title: common.label, options: [{ id: notSet, label: text('config-not-set') }, ...choices] }]}
    />
  );
  switch (entry.form) {
    case 'yes-no': {
      const choices = [
        { id: 'true', label: text('config-on') },
        { id: 'false', label: text('config-off') },
      ];
      return pick(choices, value === null ? null : String(value), (id) =>
        change(id === null ? null : id === 'true'),
      );
    }
    case 'choice': {
      const saved = form.stored?.[name];
      const choices = entry.choices.filter(({ id, isOld }) => !isOld || id === saved);
      const options = choices.map(({ id, isOld }) => {
        const label = valueText(name, id);
        return { id, label: isOld ? `${label} (${id})` : label };
      });
      return pick(options, value as string | null, change);
    }
    case 'number':
      return (
        <NumberField
          {...common}
          value={value as number | null | Unclear}
          onChange={change}
          isWhole={entry.isWhole}
        />
      );
    case 'secret':
      return <Secret {...common} name={name} />;
    case 'options':
    case 'mapping':
      return <GrowingTextField {...common} value={String(value ?? '')} onChange={change} isCode />;
    default:
      return <TextInputField {...common} value={String(value ?? '')} onChange={change} />;
  }
}

/**
 * Nobody can read a saved secret, so the field shows a row of dots for it. It is empty while it has the focus. If
 * the user leaves it empty, the saved one stays.
 */
function Secret({
  name,
  hint,
  ...common
}: {
  name: Setting;
  label: string;
  hint: ReactNode;
  error: string | undefined;
  isReadOnly: boolean;
}) {
  const { text } = useLanguage();
  const { value, change, hasSecret, stored } = useForm();
  const isKept = hasSecret(name) && value(name) === stored?.[name];
  return (
    <SecretField
      isStored={isKept}
      {...common}
      value={isKept ? '' : String(value(name) ?? '')}
      onChange={(typed) => change(name, typed.trim() ? typed : hasSecret(name) ? stored?.[name] : null)}
      hint={
        <>
          {hasSecret(name) && (
            <span className={styles.line}>
              {text(value(name) === null ? 'config-key-goes' : 'config-key-stored')}
            </span>
          )}
          {hint}
        </>
      }
    />
  );
}

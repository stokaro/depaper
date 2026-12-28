import { type ReactNode, useEffect, useEffectEvent, useId, useRef } from 'react';
import type { CustomField, CustomValue } from '../api/client.ts';
import { ActionButton } from '../parts/button.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { isCustomKey } from './custom-fields.ts';
import { customText } from './custom-text.ts';
import { placeOfDifference } from './difference.ts';
import styles from './document-form.module.css';
import type { Names } from './names.ts';
import type { Fields } from './save-document.ts';
import { tagNames } from './tag-words.ts';
import type { DocumentFormState } from './use-document-form.ts';

/** The input of a field. One with several inputs marks the most important one. */
export const inputOf = (line: HTMLElement | null | undefined) =>
  line?.querySelector<HTMLElement>('[data-main]') ?? line?.querySelector<HTMLElement>('input, textarea');

/** A field with what belongs to it: the controls beside it, and the value that somebody else has saved. */
export function Line({
  name,
  form,
  names,
  field,
  controls,
  help,
  offers,
  children,
}: {
  name: keyof Fields;
  form: DocumentFormState;
  /** For the fields that every document has. */
  names?: Names;
  /** For a custom field. */
  field?: CustomField;
  controls?: ReactNode;
  /** A way out when the entry is no value. */
  help?: ReactNode;
  /** What the server suggests. It stands beside the label, and comes behind the field for the keyboard. */
  offers?: ReactNode;
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  const { stored, values, conflicts, deleted, change, keepOwn, sought, onFound } = form;
  const leftTags = name === 'tags' ? form.leftTags : undefined;
  const line = useRef<HTMLDivElement>(null);
  const question = useRef<HTMLFieldSetElement>(null);
  const questionId = useId();
  const isConflict = conflicts.includes(name);
  const isDeleted = isCustomKey(name) && deleted.includes(name);
  const isSought = sought === name && (isConflict || isDeleted || form.open.includes(name));
  const show = useEffectEvent(() => {
    const wrong = line.current?.querySelector<HTMLElement>('[aria-invalid="true"]');
    const hasQuestion = isConflict && !form.open.includes(name);
    const target = hasQuestion ? question.current : (wrong ?? inputOf(line.current));
    target?.scrollIntoView({ block: 'center' });
    target?.focus({ preventScroll: true });
    onFound();
  });
  useEffect(() => {
    if (isSought) show();
  }, [isSought]);
  // The question goes away with the decision. The focus stays at the field.
  const decide = (decision: () => void) => () => {
    line.current?.focus({ preventScroll: true });
    decision();
  };
  const theirs = () => {
    const value = stored[name];
    if (field) return customText(field, value as CustomValue, { text, dates }) ?? text('no-value');
    if (value === null || value === '') return text('no-value');
    if (name === 'created') return dates.day(String(value));
    if (name === 'correspondent' || name === 'document_type' || name === 'storage_path')
      return names?.[name]?.get(Number(value))?.name ?? text('private');
    return placeOfDifference(String(value), String(values[name] ?? ''));
  };
  const asked = () => {
    if (leftTags) {
      const [tags = '', parents = ''] = [leftTags.tags, leftTags.parents].map((ids) =>
        tagNames(ids, names?.tag, text),
      );
      return text(leftTags.areNew ? 'tags-new-below' : 'tags-left-below', {
        count: leftTags.tags.length,
        tags,
        parents,
      });
    }
    return stored[name] === undefined ? text('conflict-gone') : text('conflict-value', { value: theirs() });
  };
  return (
    <div
      ref={line}
      tabIndex={-1}
      data-field={name}
      className={`${styles.line} ${name === 'content' ? styles.fill : ''}`}
    >
      {children}
      {offers}
      {controls && <div className={styles.controls}>{controls}</div>}
      {help && <div className={styles.help}>{help}</div>}
      {isConflict && (
        // The focus goes to the question and not to an answer, so that Enter decides nothing by accident.
        <fieldset ref={question} tabIndex={-1} className={styles.conflict} aria-labelledby={questionId}>
          {/* No legend: WebKit draws the box from the middle of a legend. */}
          <p id={questionId} role="status">
            {asked()}
          </p>
          <ActionButton onPress={decide(leftTags?.keep ?? (() => change(name, stored[name])))}>
            {text(leftTags ? 'tags-keep-all' : 'conflict-take')}
          </ActionButton>
          <ActionButton onPress={decide(leftTags?.remove ?? (() => keepOwn(name, stored[name])))}>
            {text(leftTags ? 'tags-remove-all' : 'conflict-keep')}
          </ActionButton>
        </fieldset>
      )}
    </div>
  );
}

import { useEffect, useRef, useState } from 'react';
import type { FieldDialogProps } from '../custom-fields/field-dialog.tsx';
import { may } from '../pages/table.ts';
import { IconButton } from '../parts/button.tsx';
import { CustomValueField } from '../parts/custom-value-field.tsx';
import { MinusIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { hasMouse } from '../parts/media.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { AddFieldMenu } from './add-field-menu.tsx';
import { type CustomKey, customIdOf, customKey, isCustomKey } from './custom-fields.ts';
import styles from './document-form.module.css';
import { inputOf, Line } from './line.tsx';
import type { CustomFields, SeenFields } from './use-custom-fields.ts';
import type { DocumentFormState } from './use-document-form.ts';

const loadCreateField = async () => (await import('../custom-fields/field-dialog.tsx')).FieldDialog;

/** Where the focus goes after a field came or went. */
type Target = { key: CustomKey; part: 'input' | 'remove' } | 'add';

/** The custom fields of a document, in the order in which people added them, and the way to add another one. */
export function CustomFieldsSection({
  document,
  form,
  fields,
  seen,
  mayChange,
}: {
  document: number;
  form: DocumentFormState;
  fields: CustomFields;
  /** The name and the type of a field that somebody has deleted meanwhile. */
  seen: SeenFields;
  mayChange: boolean;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { stored, values, conflicts, deleted, reasons, change, typed, type } = form;
  const area = useRef<HTMLElement>(null);
  const [isAdding, setAdding] = useState(false);
  const [newest, setNewest] = useState<CustomKey>();
  const [created, setCreated] = useState<string>();
  const [target, setTarget] = useState<Target>();

  useEffect(() => {
    if (!target) return;
    setTarget(undefined);
    const section = area.current;
    if (target === 'add') return section?.querySelector<HTMLElement>('[data-add] button')?.focus();
    const line = section?.querySelector<HTMLElement>(`[data-field="${target.key}"]`);
    const control =
      target.part === 'input' ? inputOf(line) : line?.querySelector<HTMLElement>('[data-remove] button');
    // On a phone, the focus would open a keyboard over the other fields.
    if (target.part === 'input' && !hasMouse()) return line?.scrollIntoView({ block: 'nearest' });
    // The search for documents can still be on its way.
    (control ?? line)?.focus();
  }, [target]);

  const all = Object.keys({ ...stored, ...values }).filter(isCustomKey);
  const present = all.filter((key) => values[key] !== undefined || conflicts.includes(key));
  const known = present.flatMap((key) => {
    const id = customIdOf(key) ?? 0;
    // The entry in a deleted field stays, so that the user can copy it.
    const isDeleted = deleted.includes(key);
    const field = fields?.get(id) ?? (isDeleted ? seen.get(id) : undefined);
    return field ? [{ key, field, isDeleted }] : [];
  });
  const unknown = fields === undefined ? 0 : present.length - known.length;
  if (!known.length && !unknown && (!mayChange || !fields)) return null;

  const add = (id: number) => {
    const key = customKey(id);
    change(key, null);
    return key;
  };
  const openMenu = (isOpen: boolean) => {
    setAdding(isOpen);
    if (isOpen) return setNewest(undefined);
    if (newest) setTarget({ key: newest, part: 'input' });
  };
  const remove = (key: CustomKey) => {
    const keys = known.map((one) => one.key);
    const place = keys.indexOf(key);
    const next = keys[place + 1] ?? keys[place - 1];
    change(key, undefined);
    setTarget(next ? { key: next, part: 'remove' } : 'add');
  };
  return (
    <section ref={area} className={styles.custom} aria-label={text('title-custom-fields')}>
      <h2>{text('title-custom-fields')}</h2>
      {known.map(({ key, field, isDeleted }) => (
        <Line
          key={key}
          name={key}
          form={form}
          field={field}
          controls={
            mayChange &&
            values[key] !== undefined && (
              <span data-remove>
                <IconButton
                  label={text('remove-field', { name: field.name })}
                  // The cross inside of a field only empties it.
                  icon={<MinusIcon />}
                  onPress={() => remove(key)}
                />
              </span>
            )
          }
          help={isDeleted && <p role="status">{text('field-deleted')}</p>}
        >
          {values[key] === undefined ? (
            <p>{text('field-removed', { name: field.name })}</p>
          ) : (
            <CustomValueField
              field={field}
              document={document}
              value={values[key]}
              onChange={(value) => change(key, value)}
              typed={typed[key]}
              onTyped={(next) => type(key, next)}
              error={reasons[key]}
              isReadOnly={!mayChange || isDeleted}
            />
          )}
        </Line>
      ))}
      {unknown > 0 && <p className={styles.note}>{text('custom-fields-hidden', { count: unknown })}</p>}
      {mayChange && fields !== null && (
        <div data-add>
          <AddFieldMenu
            fields={fields && [...fields.values()].filter(({ id }) => values[customKey(id)] === undefined)}
            isOpen={isAdding}
            onOpenChange={openMenu}
            onAdd={({ id }) => setNewest(add(id))}
            onCreate={
              may(myself, 'add_customfield')
                ? (name) => {
                    setAdding(false);
                    setCreated(name);
                  }
                : undefined
            }
          />
        </div>
      )}
      {created !== undefined && (
        <LaterDialog<FieldDialogProps>
          load={loadCreateField}
          suggested={created}
          isOpen
          onClose={() => setCreated(undefined)}
          onCreated={(id) => setTarget({ key: add(id), part: 'input' })}
        />
      )}
    </section>
  );
}

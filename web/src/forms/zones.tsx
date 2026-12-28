import { useMutation } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState } from 'react';
import type { CustomField } from '../api/client.ts';
import { detailsOf } from '../attributes/kinds.ts';
import type { FieldDialogProps } from '../custom-fields/field-dialog.tsx';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import fields from '../parts/fields.module.css';
import { TextInputField } from '../parts/fields.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Message, useFailureText } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useMyself } from '../start/app.tsx';
import type { MessageId, Translate } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { type Area, crop, type Size } from './area.ts';
import { color } from './drawing.tsx';
import { atPage, type Form, fromPage, sourceOf, targetOf, type Zone } from './form.ts';
import styles from './forms.module.css';
import { tryZone } from './requests.ts';

const load = async () => (await import('../custom-fields/field-dialog.tsx')).FieldDialog;
const supports = (type: CustomField['data_type']) => type !== 'documentlink' && type !== 'select';
export function targetsOf(custom: ReadonlyMap<number, CustomField> | undefined, text: Translate) {
  const targets = new Map([
    ['title', text('field-title')],
    ['asn', text('field-serial')],
    ['created', text('field-created')],
  ]);
  for (const field of custom?.values() ?? []) {
    if (supports(field.data_type)) targets.set(String(field.id), field.name + ' · #' + field.id);
  }
  return targets;
}
const transforms = {
  strip: 'forms-strip',
  none: 'forms-original',
  uppercase: 'forms-upper',
  lowercase: 'forms-lower',
  numeric: 'forms-number',
  strip_punctuation: 'forms-punctuation',
  date: 'forms-date',
  qr_code: 'forms-qr',
} as const satisfies Record<Zone['transform'], MessageId>;

function Integer({
  label,
  value,
  min,
  max = 2147483647,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max?: number;
  onChange: (value: number) => void;
}) {
  const [pending, setPending] = useState<string>();
  const finish = () => {
    if (pending !== undefined && pending !== '' && Number.isInteger(Number(pending)))
      onChange(Math.max(min, Math.min(max, Number(pending))));
    setPending(undefined);
  };
  return (
    <label className={fields.field}>
      <span className={fields.label}>{label}</span>
      <input
        className={fields.input}
        type="number"
        dir="ltr"
        min={min}
        max={max}
        value={pending ?? value}
        onBlur={finish}
        onKeyDown={(event) => {
          if (event.key === 'Enter') finish();
        }}
        onChange={(event) => {
          const next = event.target.valueAsNumber;
          if (Number.isInteger(next) && next >= min && next <= max) {
            setPending(undefined);
            onChange(next);
          } else setPending(event.target.value);
        }}
      />
    </label>
  );
}

export function Zones({
  form,
  index,
  select,
  zone,
  page,
  pages,
  targets,
  size,
  version,
  add,
  remove,
  replace,
}: {
  form: Form;
  index: number;
  select: (index: number) => void;
  zone: Zone | undefined;
  page: number;
  pages: number;
  targets: Map<string, string>;
  size: Size;
  version: number | null;
  add: (area: Area) => void;
  remove: () => void;
  replace: (zone: Zone) => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const [creating, create] = useState(false);
  const last = text('forms-last');
  const field = zone ? targetOf(zone) : '';
  const dimensions =
    zone && (zone.page === -1 ? pages : (zone.page ?? 1)) !== page ? sourceOf(form, zone) : size;
  const box = zone ? atPage(form, zone, dimensions) : undefined;
  const center = () =>
    add(
      crop(
        { x: size.width * 0.35, y: size.height * 0.45, width: size.width * 0.3, height: size.height * 0.1 },
        size,
      ),
    );
  const names = { x: 'forms-x', y: 'forms-y', width: 'forms-width', height: 'forms-height' } as const;
  return (
    <>
      <ActionButton onPress={center}>{text('forms-add')}</ActionButton>
      <div className={styles.row}>
        {form.zones.map(({ name, page }, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: a zone can be renamed and these buttons hold no field state
          <ActionButton key={i} aria-pressed={i === index} onPress={() => select(i)}>
            <span className={styles.dot} style={{ backgroundColor: color(i) }} />
            {`${name} · ${page === -1 ? last : text('page-number', { page: page ?? 1 })}`}
          </ActionButton>
        ))}
      </div>
      {zone && box && (
        <>
          <TextInputField
            label={text('forms-zone-name')}
            value={zone.name}
            onChange={(name) => replace({ ...zone, name })}
          />
          <SelectField
            label={text('forms-target')}
            value={field || undefined}
            instead={text('forms-missing-target')}
            groups={[
              {
                title: '',
                options: [
                  ...Array.from(targets, ([id, label]) => ({ id, label })),
                  ...(field && !targets.has(field)
                    ? [{ id: field, label: text('forms-missing', { id: field }), isDisabled: true }]
                    : []),
                ],
              },
            ]}
            onChange={(id) =>
              replace(
                id === 'title' || id === 'asn' || id === 'created'
                  ? { ...zone, target: id, custom_field: null }
                  : { ...zone, target: 'custom_field', custom_field: Number(id) },
              )
            }
          />
          {may(myself, 'add_customfield') && may(myself, 'view_customfield') && (
            <ActionButton onPress={() => create(true)}>{text('new-field')}</ActionButton>
          )}
          <LaterDialog<FieldDialogProps>
            load={load}
            allowsType={supports}
            isOpen={creating}
            onClose={() => create(false)}
            onCreated={(id) => replace({ ...zone, target: 'custom_field', custom_field: id })}
          />
          <CheckField
            label={last}
            value={zone.page === -1}
            onChange={(isLast) => replace({ ...zone, page: isLast ? -1 : page })}
          />
          <div className={styles.sizes}>
            {zone.page !== -1 && (
              <Integer
                label={text('page')}
                min={1}
                value={zone.page ?? 1}
                onChange={(page) => replace({ ...zone, page })}
              />
            )}
            <Integer
              label={text('mail-order')}
              value={zone.order}
              min={-2147483648}
              onChange={(order) => replace({ ...zone, order })}
            />
            {(Object.keys(names) as (keyof Area)[]).map((key) => (
              <Integer
                key={key}
                label={text(names[key])}
                value={box[key]}
                min={key === 'width' || key === 'height' ? 2 : 0}
                max={
                  {
                    x: dimensions.width - box.width,
                    y: dimensions.height - box.height,
                    width: dimensions.width - box.x,
                    height: dimensions.height - box.y,
                  }[key]
                }
                onChange={(value) => replace(fromPage(zone, { ...box, [key]: value }, dimensions))}
              />
            ))}
          </div>
          <TextInputField
            label={text('forms-languages')}
            hint={text('forms-languages-help')}
            value={zone.ocr_language}
            onChange={(ocr_language) => replace({ ...zone, ocr_language })}
          />
          <SelectField
            label={text('forms-transform')}
            value={zone.transform}
            groups={[
              {
                title: '',
                options: (Object.keys(transforms) as Zone['transform'][]).map((id) => ({
                  id,
                  label: text(transforms[id]),
                })),
              },
            ]}
            onChange={(transform) => replace({ ...zone, transform })}
          />
          <TextInputField
            label={text('forms-format')}
            hint={text('forms-format-help')}
            value={zone.date_format}
            onChange={(date_format) => replace({ ...zone, date_format })}
          />
          <TextInputField
            label={text('forms-pattern')}
            value={zone.validation_regex}
            onChange={(validation_regex) => replace({ ...zone, validation_regex })}
          />
          {version !== null && form.sample_document !== null && (
            <Test
              key={index}
              id={form.sample_document}
              version={version}
              zone={fromPage(
                zone,
                { x: zone.x, y: zone.y, width: zone.width, height: zone.height },
                sourceOf(form, zone),
              )}
            />
          )}
          <ActionButton onPress={remove}>{text('forms-remove')}</ActionButton>
        </>
      )}
    </>
  );
}

function Test({ id, version, zone }: { id: number; version: number; zone: Zone }) {
  const { text } = useLanguage();
  const failure = useFailureText();
  const test = useMutation({ mutationFn: tryZone, gcTime: 0 });
  const input = { id, version, zone };
  const current = JSON.stringify(test.variables) === JSON.stringify(input);
  const result = current ? test.data : undefined;
  const output = useRef<HTMLDivElement>(null);
  const startedAt = useRef<Element | null>(null);
  useLayoutEffect(() => {
    if (result && document.activeElement === startedAt.current) {
      output.current?.scrollIntoView({ block: 'nearest' });
    }
  }, [result]);
  return (
    <>
      <ActionButton
        onPress={() => {
          startedAt.current = document.activeElement;
          test.mutate(input);
        }}
        isDisabled={test.isPending}
      >
        {text(test.isPending ? 'loading' : 'forms-test')}
      </ActionButton>
      {current && test.error && (
        <Message kind="alarm">{detailsOf(test.error) || failure(test.error)}</Message>
      )}
      <div ref={output} role="status">
        {result && (
          <dl className={styles.result}>
            <dt>{text('forms-raw')}</dt>
            <dd>{result.raw_text ?? text('forms-no-text')}</dd>
            <dt>{text('forms-value')}</dt>
            <dd>{result.value ?? text('forms-no-value')}</dd>
            {result.regex && (
              <>
                <dt>{text('forms-pattern')}</dt>
                <dd>{result.regex}</dd>
                <dd>
                  {text(
                    result.regex_match === null
                      ? 'forms-no-value'
                      : result.regex_match
                        ? 'forms-matches'
                        : 'forms-not-matched',
                  )}
                </dd>
              </>
            )}
          </dl>
        )}
      </div>
    </>
  );
}

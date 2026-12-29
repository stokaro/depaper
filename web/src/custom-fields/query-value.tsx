import { useState } from 'react';
import type { CustomField } from '../api/client.ts';
import { CheckField } from '../parts/check-field.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { DateField } from '../parts/date-field.tsx';
import { TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { UserLabels } from '../parts/label-text.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { NumberField } from '../parts/number-field.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { isUnclear, type Unclear, useOwnText } from '../parts/unclear.ts';
import { useLanguage } from '../text/language.tsx';
import { readTypedAmount } from '../text/money.ts';
import { allYears } from '../text/typed-date.ts';
import { numberSigns, writeNumber } from '../text/typed-number.ts';
import { type Line, optionFor, relative, relativeDay, units, yesOrNo } from './query.ts';
import styles from './query-editor.module.css';

const loadLinks = async () => (await import('../parts/document-links-field.tsx')).DocumentLinksField;

interface Props {
  field: CustomField;
  line: Line;
  onTitle: (value: Typed | undefined) => void;
  onChange: (value: unknown) => void;
}

/** A comparison ignores the currency. Keep both decimal places in the address. */
function Amount({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string | null | Unclear;
  onChange: Props['onChange'];
}) {
  const { text, formats } = useLanguage();
  const signs = numberSigns(formats);
  const own = useOwnText(value, onChange);
  const shown = own.typed ?? (isUnclear(value) ? value.typed : writeNumber(value ?? '', signs));
  return (
    <TextInputField
      onBlur={own.finish}
      label={label}
      value={shown}
      onChange={(typed) =>
        own.type(typed, typed ? (readTypedAmount(typed, signs).number ?? { typed }) : null)
      }
      error={own.isWrong ? text('field-filter-amount') : undefined}
    />
  );
}

function Day({ field, line: { value }, onChange }: Props) {
  const { text } = useLanguage();
  const offset = typeof value === 'string' ? relative(value) : undefined;
  const [last, setLast] = useState(offset);
  const current = isUnclear(value) && last ? last : offset;
  const mode = value === 'today' ? 'today' : (current?.direction ?? 'fixed');
  return (
    <div className={styles.date}>
      <SelectField
        label={text('field-filter-date')}
        value={mode}
        groups={[
          {
            title: '',
            options: [
              { id: 'fixed', label: text('field-filter-fixed') },
              { id: 'today', label: text('period-today') },
              { id: 'past', label: text('field-filter-past') },
              { id: 'future', label: text('field-filter-future') },
            ],
          },
        ]}
        onChange={(next) => {
          setLast(undefined);
          if (next === 'today' || next === 'fixed') onChange(next === 'today' ? 'today' : null);
          else
            onChange(
              relativeDay({ direction: next, count: offset?.count ?? 1, unit: offset?.unit ?? 'days' }),
            );
        }}
      />
      {mode === 'fixed' && (
        <DateField
          label={field.name}
          value={typeof value === 'string' || isUnclear(value) ? value : null}
          limits={allYears}
          isOptional
          onChange={onChange}
        />
      )}
      {current && (
        <>
          <WholeNumberField
            label={text('field-filter-offset')}
            value={offset?.count ?? null}
            onChange={(count) => {
              setLast(count === null ? current : undefined);
              onChange(count === null ? { typed: '' } : relativeDay({ ...current, count }));
            }}
          />
          <SelectField
            label={text('field-filter-unit')}
            value={current.unit}
            groups={[{ title: '', options: units.map((id) => ({ id, label: text(`field-filter-${id}`) })) }]}
            onChange={(unit) => {
              if (offset) onChange(relativeDay({ ...offset, unit }));
              else setLast({ ...current, unit });
            }}
          />
        </>
      )}
    </div>
  );
}

/** An existing API value can use a spelling that the corresponding input cannot show. */
function representable({ field: { data_type: kind }, line: { value, op, keptEmpty } }: Props) {
  if (keptEmpty) return false;
  if (value === null || isUnclear(value)) return true;
  if (yesOrNo(op) || kind === 'boolean') return typeof value === 'boolean';
  if (kind === 'integer' || kind === 'float') return typeof value === 'number';
  if (kind === 'date') {
    if (typeof value !== 'string') return false;
    if (value === 'today' || relative(value)) return true;
    const iso = /^\d{4}-\d{2}-\d{2}$/.test(value) && !value.startsWith('0000') && new Date(value);
    return !!iso && Number.isFinite(iso.getTime()) && iso.toISOString().slice(0, 10) === value;
  }
  if (kind === 'documentlink') return Array.isArray(value) && value.every(Number.isSafeInteger);
  if (kind === 'select' && op === 'in')
    return Array.isArray(value) && value.every((item) => typeof item === 'string');
  if (kind === 'monetary' && op !== 'icontains') return /^-?\d+(\.\d{1,2})?$/.test(String(value));
  return typeof value === 'string';
}

function Value(props: Props) {
  const {
    field,
    line: { op, value },
    onChange,
  } = props;
  const { text } = useLanguage();
  const label = field.name;
  if (!representable(props))
    return (
      <code className={styles.raw} dir="auto">
        {JSON.stringify(value)}
      </code>
    );
  if (yesOrNo(op) || field.data_type === 'boolean')
    return (
      <SelectField
        label={label}
        value={typeof value === 'boolean' ? String(value) : undefined}
        instead={text('field-filter-value')}
        groups={[
          {
            title: '',
            options: [
              { id: 'true', label: text('yes') },
              { id: 'false', label: text('no') },
            ],
          },
        ]}
        onChange={(answer) => onChange(answer === 'true')}
      />
    );
  if (field.data_type === 'date') return <Day {...props} />;
  if (field.data_type === 'select') {
    const options = field.extra_data?.select_options ?? [];
    if (op === 'exact') {
      const chosen = optionFor(options, value);
      return (
        <SelectField
          hasUserOptions
          label={label}
          value={chosen?.id ?? (typeof value === 'string' ? value : undefined)}
          instead={text('field-filter-value')}
          hint={value && !chosen ? text('option-gone') : undefined}
          groups={[{ title: '', options }]}
          onChange={onChange}
        />
      );
    }
    const selected = Array.isArray(value) ? value : [];
    const retired = new Set(
      selected.filter((v): v is string => typeof v === 'string' && !optionFor(options, v)),
    );
    return (
      <fieldset className={styles.options}>
        <legend>
          <bdi>{label}</bdi>
        </legend>
        {Array.from(retired, (id) => (
          <CheckField key={id} label={id} value onChange={() => onChange(selected.filter((v) => v !== id))} />
        ))}
        {options.map(({ id, label }) => {
          const chosen = selected.some((v) => optionFor(options, v)?.id === id);
          return (
            <CheckField
              key={id}
              label={label}
              value={chosen}
              onChange={(checked) =>
                onChange(
                  checked ? [...selected, id] : selected.filter((v) => optionFor(options, v)?.id !== id),
                )
              }
            />
          );
        })}
      </fieldset>
    );
  }
  if (field.data_type === 'documentlink')
    return (
      <LaterPart
        load={loadLinks}
        label={label}
        needsChange={false}
        failedLabel={label}
        typed={props.line.title}
        onTyped={props.onTitle}
        value={Array.isArray(value) ? value : []}
        onChange={onChange}
      />
    );
  if (field.data_type === 'integer' || field.data_type === 'float')
    return (
      <NumberField
        label={label}
        value={typeof value === 'number' || isUnclear(value) ? value : null}
        isWhole={field.data_type === 'integer'}
        onChange={onChange}
      />
    );
  if (field.data_type === 'monetary' && op !== 'icontains')
    return (
      <Amount
        label={label}
        value={isUnclear(value) ? value : value === null ? null : String(value)}
        onChange={onChange}
      />
    );
  return <TextInputField label={label} value={typeof value === 'string' ? value : ''} onChange={onChange} />;
}

export const QueryValue = (props: Props) => (
  <UserLabels>
    <Value {...props} />
  </UserLabels>
);

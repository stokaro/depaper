import { lazy, Suspense, useMemo } from 'react';
import type { CustomField, CustomValue } from '../api/client.ts';
import { useLanguage } from '../text/language.tsx';
import { allYears } from '../text/typed-date.ts';
import { ChoiceField, type Typed } from './choice-fields.tsx';
import { DateField } from './date-field.tsx';
import { type FieldProps, GrowingTextField, TextInputField } from './fields.tsx';
import { UserLabels } from './label-text.tsx';
import { LinkField } from './link-field.tsx';
import { Loading } from './loading.tsx';
import { MoneyField } from './money-field.tsx';
import { NumberField } from './number-field.tsx';
import { isUnclear, type Unclear } from './unclear.ts';
import { YesNoField } from './yes-no-field.tsx';

const DocumentLinksField = lazy(() =>
  import('./document-links-field.tsx').then((part) => ({ default: part.DocumentLinksField })),
);

export type CustomEntry = CustomValue | Unclear;

interface CustomValueProps extends Omit<FieldProps<CustomEntry>, 'label' | 'hint'> {
  field: Pick<CustomField, 'name' | 'data_type' | 'extra_data'>;
  /** The document that has the value, if it is only one. */
  document?: number | undefined;
  /** A name that the user has typed and that is no choice yet. */
  typed: Typed | undefined;
  onTyped: (typed: Typed | undefined) => void;
}

/** The input that fits to the type of a custom field. Null means that the field has no value. */
export const CustomValueField = (props: CustomValueProps) => (
  <UserLabels>
    <FieldOfType {...props} />
  </UserLabels>
);

function FieldOfType({
  field,
  document,
  typed,
  onTyped,
  value,
  onChange,
  error,
  isReadOnly,
}: CustomValueProps) {
  const { text } = useLanguage();
  const common = { label: field.name, onChange, error, isReadOnly };
  const options = field.extra_data?.select_options;
  const items = useMemo(() => options?.map(({ id, label }) => ({ id, name: label })) ?? [], [options]);
  const line = typeof value === 'string' ? value : '';
  const lineProps = { ...common, value: line, onChange: (next: string) => onChange(next || null) };
  const textOrUnclear = typeof value === 'string' || isUnclear(value) ? value : null;
  const number = typeof value === 'number' || isUnclear(value) ? value : null;
  switch (field.data_type) {
    case 'string':
      return <TextInputField {...lineProps} />;
    case 'longtext':
      return <GrowingTextField {...lineProps} />;
    case 'url':
      return <LinkField {...lineProps} />;
    case 'date':
      return <DateField {...common} value={textOrUnclear || null} isOptional limits={allYears} />;
    case 'boolean':
      return <YesNoField {...common} value={typeof value === 'boolean' ? value : null} />;
    case 'integer':
      return <NumberField {...common} value={number} isWhole />;
    case 'float':
      return <NumberField {...common} value={number} />;
    case 'monetary':
      return (
        <MoneyField
          {...common}
          value={textOrUnclear || null}
          currency={field.extra_data?.default_currency ?? undefined}
        />
      );
    case 'select': {
      const isGone = line !== '' && !items.some(({ id }) => id === line);
      return (
        <ChoiceField<string>
          {...common}
          value={line || null}
          items={items}
          typed={typed}
          onTyped={onTyped}
          hint={isGone ? text('option-gone') : undefined}
        />
      );
    }
    case 'documentlink':
      return (
        <Suspense fallback={<Loading />}>
          <DocumentLinksField
            {...common}
            value={Array.isArray(value) ? value : []}
            onChange={(next) => onChange(next.length ? next : null)}
            typed={typed}
            onTyped={onTyped}
            without={document}
          />
        </Suspense>
      );
  }
}

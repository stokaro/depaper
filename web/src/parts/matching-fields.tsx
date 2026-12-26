import { useLanguage } from '../text/language.tsx';
import { CheckField } from './check-field.tsx';
import { TextInputField } from './fields.tsx';
import { type Matching, matchingRules, ruleOf } from './matching.ts';
import { Message } from './message.tsx';
import { SelectField } from './select-field.tsx';

/**
 * The rule by which the server gives a tag, a correspondent, a type or a path to a document. The pattern stays
 * when the user changes to a rule without one, and comes back with the next rule that has one.
 */
export function MatchingFields({
  value,
  onChange,
  reasons = {},
}: {
  value: Matching;
  onChange: <Field extends keyof Matching>(field: Field, value: Matching[Field]) => void;
  /** The words of the server, by the names of the fields. */
  reasons?: Readonly<Partial<Record<string, string>>>;
}) {
  const { text } = useLanguage();
  const rule = ruleOf(value.matching_algorithm);
  return (
    <>
      <SelectField
        label={text('matching')}
        value={String(value.matching_algorithm)}
        onChange={(id) => onChange('matching_algorithm', Number(id))}
        groups={[
          {
            title: '',
            options: matchingRules.map(({ id, name, help }) => ({
              id: String(id),
              label: text(name),
              note: text(help),
            })),
          },
        ]}
        hint={rule && text(rule.help)}
        error={reasons.matching_algorithm}
      />
      {rule?.hasPattern && (
        <>
          <TextInputField
            label={text('matching-pattern')}
            value={value.match}
            onChange={(match) => onChange('match', match)}
            error={reasons.match}
          />
          <CheckField
            label={text('matching-ignore-case')}
            value={value.is_insensitive}
            onChange={(isOn) => onChange('is_insensitive', isOn)}
            error={reasons.is_insensitive}
          />
        </>
      )}
      {/* The automatic rule comes with #104, and then this goes away. */}
      {rule?.id === 6 && <Message kind="info">{text('matching-planned')}</Message>}
    </>
  );
}

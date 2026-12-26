import { wordsOf } from '../documents/filters/words.ts';
import { filtersFrom, orderFields, withFilters } from '../documents/list-address.ts';
import type { ListView } from '../documents/list-page.tsx';
import type { Names } from '../documents/names.ts';
import { ActionButton } from '../parts/button.tsx';
import { Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { ImpossibleFilters } from './impossible-filters.tsx';
import { leavingRules, parameterOf, type Rule, readRules, withoutRule } from './rules.ts';
import { isChanged, takenOut, type View, withoutThisRule } from './state.ts';
import type { ListPlace } from './use-place.ts';
import { useIsRefused, useNoSave } from './use-save-view.ts';
import styles from './views.module.css';

/** What the user has to know about a view, above its list. */
export function ViewNotes({
  place,
  names,
  view,
  save,
}: {
  place: ListPlace;
  names: Names;
  view: View;
  save: ListView['save'];
}) {
  const { text } = useLanguage();
  const { address, setAddress } = place;
  const filters = filtersFrom(address);
  const noSave = useNoSave(view, address);
  const changed = isChanged(address, view);
  const without = takenOut(address, view);
  const leaving = leavingRules(filters, view.filter_rules, without);
  const unusable = readRules(view.filter_rules).unusable.filter(
    (index) => !without.includes(index) && !leaving.includes(index),
  );
  const isRefused = useIsRefused(view);
  const hasOtherOrder = view.sort_field !== null && !orderFields.some((field) => field === view.sort_field);
  return (
    <>
      {changed && isRefused && save && (
        <Message
          kind="alarm"
          actions={
            <ActionButton isDisabled={save.isDisabled} onPress={save.run}>
              {text('view-save')}
            </ActionButton>
          }
        >
          {text('view-changed-meanwhile', { name: view.name })}
        </Message>
      )}
      {changed && noSave === 'view-foreign' && <Message kind="info">{text('view-foreign')}</Message>}
      {changed && noSave === 'view-impossible' && (
        <ImpossibleFilters
          impossible={withoutRule(filters)}
          filters={filters}
          names={names}
          onRemove={(name) => setAddress((current) => withFilters(current, [name]))}
        />
      )}
      {unusable.length > 0 && (
        <Message kind="info">
          <p>{text('view-unusable', { count: unusable.length })}</p>
          <ul className={styles.list}>
            {unusable.map((index) => (
              <UnusableRule
                key={index}
                rule={view.filter_rules[index] as Rule}
                names={names}
                onRemove={() =>
                  setAddress((current) => withoutThisRule(current, view.filter_rules[index] as Rule))
                }
              />
            ))}
          </ul>
        </Message>
      )}
      {leaving.length > 0 && (
        <Message kind="info">
          <p>{text('view-leaving', { count: leaving.length })}</p>
          <ul className={styles.list}>
            {leaving.map((index) => (
              <UnusableRule key={index} rule={view.filter_rules[index] as Rule} names={names} />
            ))}
          </ul>
        </Message>
      )}
      {hasOtherOrder && !address.has('sort') && <Message kind="info">{text('view-other-order')}</Message>}
    </>
  );
}

function UnusableRule({
  rule,
  names,
  onRemove,
}: {
  rule: Rule;
  names: Names;
  /** It is missing for a rule that goes away with the next save. */
  onRemove?: () => void;
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  const value = rule.value ?? '';
  const words = () => {
    if (rule.rule_type === 21) return text('view-rule-similar', { id: value });
    if (rule.rule_type === 42) return text('view-rule-fields');
    const name = parameterOf(rule);
    return name
      ? wordsOf(name, value, { text, dates, names })
      : text('view-rule-unknown', { number: rule.rule_type });
  };
  return (
    <li>
      <span dir="auto">{words()}</span>
      {onRemove && (
        <ActionButton aria-label={text('view-take-out-of', { name: words() })} onPress={onRemove}>
          {text('view-take-out')}
        </ActionButton>
      )}
    </li>
  );
}

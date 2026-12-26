import type { Name, Person } from '../api/client.ts';
import { useLanguage } from '../text/language.tsx';
import { ChoiceField, type Typed } from './choice-fields.tsx';
import fieldStyles from './fields.module.css';
import { ManyField } from './many-field.tsx';
import { Failure, Message } from './message.tsx';
import { type People, unseenLists } from './people.ts';
import { isGivenAway, type Sharing, type SharingTyped } from './sharing.ts';
import styles from './sharing-fields.module.css';

const items = <Item,>(names: ReadonlyMap<number, Item> | null | undefined) =>
  names ? [...names.values()] : undefined;

const hasOtherName = ({ name, username }: Person) => !name.includes(username);

/** The search finds people by their user names too, and the list shows these, so that the reason is visible. */
const byBothNames = {
  fullName: (person: Person) => (hasOtherName(person) ? `${person.name} ${person.username}` : person.name),
  option: (person: Person) => (
    <span dir="auto">
      <bdi>{person.name}</bdi>
      {hasOtherName(person) && (
        <span className={fieldStyles.above}>
          {' '}
          <bdi>{person.username}</bdi>
        </span>
      )}
    </span>
  ),
};

/**
 * The owner of an object, and the users and groups that may see or change it. Users and groups without a name
 * here stay, and the fields say how many there are.
 */
export function SharingFields({
  value,
  storedOwner,
  onChange,
  typed,
  onTyped,
  people,
  reasons = {},
  isReadOnly = false,
  isReplaced = false,
}: {
  value: Sharing;
  /** The present owner of one object. The user gets a warning before giving away an own object or a free one. */
  storedOwner?: number | null;
  onChange: <Field extends keyof Sharing>(field: Field, value: Sharing[Field]) => void;
  typed: SharingTyped;
  onTyped: (field: keyof Sharing, typed: Typed | undefined) => void;
  /** From `usePeople`. */
  people: People;
  /** The words of the server, by the names of the fields. */
  reasons?: Readonly<Partial<Record<keyof Sharing, string>>>;
  isReadOnly?: boolean;
  /** The entries take the place of all present ones. The dialog then says who loses the access. */
  isReplaced?: boolean;
}) {
  const { text } = useLanguage();
  const { users, groups, myself, failed } = people;
  const typing = (field: keyof Sharing) => ({
    typed: typed[field],
    onTyped: (next: Typed | undefined) => onTyped(field, next),
    error: reasons[field],
  });
  // Who may not see the users can still take an object or give it up.
  const owners = users === null ? [myself] : items(users);
  const isPrivate = value.owner !== null && !!owners && !owners.some(({ id }) => id === value.owner);
  const holders = (way: 'view' | 'change') => (
    <fieldset className={styles.holders}>
      <legend>{text(way === 'view' ? 'access-view' : 'access-change')}</legend>
      <ManyField<Person>
        {...byBothNames}
        label={text('access-users')}
        value={value[`${way}_users`]}
        onChange={(next) => onChange(`${way}_users`, next)}
        {...typing(`${way}_users`)}
        items={users === null ? [] : items(users)}
        isReadOnly={isReadOnly || users === null}
        hidden={(count) => text('unknown-users', { count })}
        empty={text('no-users')}
      />
      <ManyField<Name>
        label={text('access-groups')}
        value={value[`${way}_groups`]}
        onChange={(next) => onChange(`${way}_groups`, next)}
        {...typing(`${way}_groups`)}
        items={groups === null ? [] : items(groups)}
        isReadOnly={isReadOnly || groups === null}
        hidden={(count) => text('unknown-groups', { count })}
        empty={text('no-groups')}
      />
      {way === 'change' && <p className={styles.hint}>{text('access-change-hint')}</p>}
    </fieldset>
  );
  const lists = unseenLists(people);
  return (
    <div className={styles.fields}>
      {failed && <Failure error={failed.error} onRetry={failed.again} />}
      {lists && (
        <Message kind="info">{text(isReplaced ? 'access-unseen-lists' : 'access-unseen', { lists })}</Message>
      )}
      <ChoiceField<number, Person>
        {...byBothNames}
        label={text('column-owner')}
        value={value.owner}
        onChange={(next) => onChange('owner', next)}
        {...typing('owner')}
        items={owners}
        isReadOnly={isReadOnly}
        hint={isPrivate ? text('private-value') : value.owner === null ? text('access-no-owner') : undefined}
      />
      {isGivenAway(storedOwner, value.owner, myself) && (
        <Message kind="info">{text('access-given-away')}</Message>
      )}
      {holders('view')}
      {holders('change')}
    </div>
  );
}

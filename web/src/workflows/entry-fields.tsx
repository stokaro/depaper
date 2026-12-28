import type { ReactNode } from 'react';
import type { Name, Tag } from '../api/client.ts';
import { CheckField } from '../parts/check-field.tsx';
import { type Choice, ChoiceField, type Typed } from '../parts/choice-fields.tsx';
import { ManyField } from '../parts/many-field.tsx';
import { useTagOptions } from '../parts/tag-options.tsx';
import { tagColors } from '../preferences/theme.ts';
import { useLanguage } from '../text/language.tsx';
import type { Lists } from './use-lists.ts';

/** What the fields of a trigger or an action need. */
export interface EntryForm<One extends object> {
  value: One;
  change: (changes: Partial<One>) => void;
  /** Why the entry cannot be saved, by the names of the fields: from the page, or from the server. */
  reasons: Readonly<Record<string, string | undefined>>;
  /** The names that the user has typed and that are no choice yet. */
  typed: Readonly<Record<string, Typed | undefined>>;
  onTyped: (name: string, typed: Typed | undefined) => void;
  lists: Lists;
}

type Known<Item> = ReadonlyMap<number, Item> | null | undefined;
const itemsOf = <Item,>(names: Known<Item>) => (names === null ? [] : names && [...names.values()]);

/** The names of the fields whose values have this type. */
type FieldWith<One, Value> = {
  [Name in keyof One]-?: One[Name] extends Value ? (Value extends One[Name] ? Name : never) : never;
}[keyof One] &
  string;

interface NameFieldProps<One extends object, Value> {
  form: EntryForm<One>;
  name: FieldWith<One, Value>;
  label: string;
  hint?: string | undefined;
}

const common = <One extends object, Value>({ form, name, label, hint }: NameFieldProps<One, Value>) => ({
  label,
  hint,
  value: form.value[name] as Value,
  onChange: (value: Value) => form.change({ [name]: value } as unknown as Partial<One>),
  error: form.reasons[name],
  typed: form.typed[name],
  onTyped: (typed: Typed | undefined) => form.onTyped(name, typed),
});

/** One name from a list, or none. */
export function OneName<One extends object, Item extends Choice = Name>({
  items,
  ...props
}: NameFieldProps<One, number | null> & { items: Known<Item> }) {
  const { text } = useLanguage();
  const field = common<One, number | null>(props);
  const isPrivate = field.value !== null && !!items && !items.has(field.value);
  return (
    <ChoiceField<number, Item>
      {...field}
      items={itemsOf(items)}
      hint={isPrivate || (items === null && field.value !== null) ? text('private-value') : field.hint}
    />
  );
}

/** Any number of names from a list. */
export function ManyNames<One extends object>({
  items,
  ...props
}: NameFieldProps<One, number[]> & { items: Known<Name> }) {
  const { text } = useLanguage();
  return (
    <ManyField<Name>
      {...common<One, number[]>(props)}
      items={itemsOf(items)}
      hidden={(count) => text('private-names', { count })}
      empty={text('nothing-chosen')}
    />
  );
}

/**
 * Tags for a filter, or to take away. Unlike the tags of a document, they come alone: with the tag above it, a
 * filter would mean other documents, and an action would take more away.
 */
export function PlainTags<One extends object>({
  items,
  ...props
}: NameFieldProps<One, number[]> & { items: Known<Tag> }) {
  const { text } = useLanguage();
  const { fullName, option } = useTagOptions(itemsOf(items));
  return (
    <ManyField<Tag>
      {...common<One, number[]>(props)}
      items={itemsOf(items)}
      hidden={(count) => text('private-tags', { count })}
      empty={text('nothing-chosen')}
      fullName={fullName}
      option={option}
      colors={(tag) => tagColors(tag.color)}
    />
  );
}

/** A box. */
export function Switch<One extends object>({
  form,
  name,
  label,
  hint,
}: NameFieldProps<One, boolean>): ReactNode {
  return (
    <CheckField
      label={label}
      hint={hint}
      value={form.value[name] as boolean}
      onChange={(value) => form.change({ [name]: value } as unknown as Partial<One>)}
      error={form.reasons[name]}
    />
  );
}

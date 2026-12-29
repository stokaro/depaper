import { useLayoutEffect, useRef, useState } from 'react';
import type { CustomField } from '../api/client.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { GrowingTextField } from '../parts/fields.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { CrossIcon, PlusIcon } from '../parts/icons.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  blank,
  changeField,
  changeOperator,
  emptyLine,
  type Group,
  type Line,
  operators,
  readGroup,
  writeGroup,
} from './query.ts';
import styles from './query-editor.module.css';
import { QueryValue } from './query-value.tsx';

type Fields = ReadonlyMap<number, CustomField>;
interface Props {
  fields: Fields;
  query: string;
  onChange: (next: string, typing?: boolean) => void;
  // Workflow forms retain unfinished input when a trigger is hidden.
  unfinished?: string;
  onDraft?: (text: string | undefined) => void;
  focus?: boolean;
}

function Condition({
  fields,
  line,
  change,
}: {
  fields: Fields;
  line: Line;
  change: (line: Line, typing?: boolean) => void;
}) {
  const { text } = useLanguage();
  const all = Array.from(fields.values());
  const field =
    typeof line.field === 'number' ? fields.get(line.field) : all.find((f) => f.name === line.field);
  const known = field ? operators(field.data_type) : [];
  const options = known.map((id) => {
    if (field?.data_type === 'date' && id === 'gte') return { id, label: text('field-filter-since') };
    if (field?.data_type === 'date' && id === 'lte') return { id, label: text('field-filter-through') };
    return { id, label: text(`field-filter-${id}`) };
  });
  const op = known.find((value) => value === line.op);
  const unknown = !field && line.field !== null;
  return (
    <div className={styles.line}>
      <SelectField
        hasUserOptions
        label={text('field-filter-field')}
        value={field ? String(field.id) : undefined}
        instead={
          unknown ? text('field-filter-unknown', { field: String(line.field) }) : text('field-filter-choose')
        }
        groups={[{ title: '', options: all.map(({ id, name }) => ({ id: String(id), label: name })) }]}
        onChange={(id) => {
          const chosen = fields.get(Number(id));
          if (chosen && chosen !== field) change(changeField(line, chosen.id, chosen.data_type));
        }}
      />
      {field && (
        <SelectField
          label={text('field-filter-operator')}
          value={op}
          instead={line.op}
          groups={[{ title: '', options }]}
          onChange={(next) => change(changeOperator(line, next))}
        />
      )}
      {field && op ? (
        <QueryValue
          key={field.id + op}
          field={field}
          line={line}
          onTitle={(title) => change({ ...line, title })}
          onChange={(value) =>
            change(
              { field: line.field, key: line.key, op: line.op, value },
              line.value !== null &&
                !['boolean', 'select', 'documentlink'].includes(field.data_type) &&
                op !== 'exists' &&
                op !== 'isnull',
            )
          }
        />
      ) : (
        line.field !== null && (
          <code className={styles.raw} dir="auto">
            {JSON.stringify([line.field, line.op, line.value])}
          </code>
        )
      )}
    </div>
  );
}

interface Block {
  group: Group;
  fields: Fields;
  depth: number;
  change: (next: Group, typing?: boolean) => void;
}

function height(group: Group): number {
  return 1 + group.items.reduce((max, item) => ('join' in item ? Math.max(max, height(item)) : max), 0);
}

function Conditions({ group, fields, depth, change }: Block) {
  const { text } = useLanguage();
  const { items, join } = group;
  const [first] = items;
  const negate = items.length === 1 && first && 'join' in first;
  const joins = [
    { id: 'OR', label: text('field-filter-or') },
    { id: 'AND', label: text('field-filter-and') },
  ];
  if (negate || join === 'NOT') joins.push({ id: 'NOT', label: text('field-filter-not') });
  const full = items.length >= 5 || depth > 4 || (join === 'NOT' && depth + height(group) > 4);
  const edit = (key: number, next?: Line | Group, typing?: boolean) => {
    const remaining = items.filter((item) => item.key !== key);
    const keep = next && (!('items' in next) || next.items.length);
    change(
      { ...group, items: keep ? items.map((item) => (item.key === key ? next : item)) : remaining },
      typing,
    );
  };
  const add = (inner: boolean) => {
    const key = Math.max(-1, ...items.map((item) => item.key)) + 1;
    const next = inner ? blank(key) : emptyLine(key);
    // Keep the negation on the existing expression when it gets a neighbor.
    if (join === 'NOT') change({ ...group, join: 'OR', items: [{ ...group, key: 0 }, next] });
    else change({ ...group, items: [...items, next] });
  };
  return (
    <fieldset aria-label={text('field-filter-group')} className={styles.group}>
      {items.map((item, index) => {
        const inner = 'join' in item;
        return (
          <fieldset
            className={styles.row}
            key={item.key}
            aria-label={text(inner ? 'field-filter-subgroup' : 'field-filter-row', {
              number: String(index + 1),
            })}
          >
            {inner ? (
              <Conditions
                group={item}
                fields={fields}
                depth={depth + 1}
                change={(next, typing) => edit(item.key, next, typing)}
              />
            ) : (
              <Condition
                fields={fields}
                line={item}
                change={(next, typing) => edit(item.key, next, typing)}
              />
            )}
            <IconButton
              icon={<CrossIcon />}
              label={text(inner ? 'field-filter-drop-group' : 'field-filter-drop')}
              onPress={() => edit(item.key)}
            />
          </fieldset>
        );
      })}
      <div className={styles.actions}>
        <SelectField
          label={text('field-filter-join')}
          value={join}
          groups={[{ title: '', options: joins }]}
          onChange={(next) => change({ ...group, join: next as Group['join'] })}
        />
        <ActionButton isDisabled={full} onPress={() => add(false)}>
          <PlusIcon />
          {text('condition-add')}
        </ActionButton>
        <ActionButton isDisabled={full || depth >= 4} onPress={() => add(true)}>
          <PlusIcon />
          {text('field-filter-add-group')}
        </ActionButton>
      </div>
    </fieldset>
  );
}

export function QueryEditor({ query, fields, onChange, onDraft, unfinished, focus }: Props) {
  const { text } = useLanguage();
  const { ref, ...stays } = useFocusStays('input,button');
  const [group, setGroup] = useState<Group | undefined>(() =>
    unfinished && !unfinished.startsWith('raw:') ? (JSON.parse(unfinished) as Group) : readGroup(query),
  );
  const [raw, setRaw] = useState(unfinished?.startsWith('raw:') ? unfinished.slice(4) : query);
  const [last, setLast] = useState(query);
  if (last !== query) {
    setLast(query);
    setRaw(query);
    setGroup(readGroup(query));
  }
  const started = useRef(false);
  useLayoutEffect(() => {
    if (focus && !started.current && ref.current) {
      started.current = true;
      ref.current.querySelector<HTMLElement>('button,textarea')?.focus();
    }
  }, [focus, ref]);
  if (!group)
    return (
      <GrowingTextField
        label={text('condition-fields')}
        isCode
        value={raw}
        onChange={(next) => {
          setRaw(next);
          const parsed = readGroup(next);
          if (next && (!parsed || writeGroup(parsed) === undefined)) {
            onDraft?.(`raw:${next}`);
            return;
          }
          onDraft?.(undefined);
          onChange(next);
        }}
        hint={text('field-filter-json')}
      />
    );
  const change = (next: Group, typing?: boolean) => {
    const encoded = writeGroup(next);
    setGroup(next.items.length ? next : blank());
    onDraft?.(encoded === undefined ? JSON.stringify(next) : undefined);
    if (encoded !== undefined && (!encoded || encoded !== query)) {
      setLast(encoded);
      onChange(encoded, typing);
    }
  };
  return (
    <div
      className={styles.editor}
      ref={(element) => {
        ref.current = element;
      }}
      {...stays}
    >
      <Conditions fields={fields} group={group} depth={1} change={change} />
      {writeGroup(group) === undefined &&
        (group.items.length > 1 ||
          group.items.some((item) => ('field' in item ? item.field !== null : true))) && (
          <p className={styles.note} role="status">
            {text('field-filter-pending')}
          </p>
        )}
    </div>
  );
}

import { Fragment, type ReactNode, useMemo, useState } from 'react';
import type { Counts } from '../../api/client.ts';
import { fieldFilters } from '../../custom-fields/query.ts';
import { may } from '../../pages/table.ts';
import { ActionButton } from '../../parts/button.tsx';
import { DownIcon, UpIcon } from '../../parts/icons.tsx';
import { useNarrow } from '../../parts/media.ts';
import { tagsBelow } from '../../parts/tag-tree.ts';
import { useMyself } from '../../start/app.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import { ChoiceMenu, ChoiceSwitch } from './choice-menu.tsx';
import {
  noTags,
  type OneOf,
  readOneOf,
  readTags,
  readText,
  type TagChoice,
  tagState,
  toggleOneOf,
  toggleTag,
  writeOneOf,
  writeTags,
} from './choices.ts';
import { DateMenu } from './date-menu.tsx';
import { isActive, readDate } from './dates.ts';
import { FieldMenu } from './field-menu.tsx';
import styles from './filter-bar.module.css';
import { OtherFilters } from './other-filters.tsx';
import { dateNames, restOf, withRest } from './query.ts';
import { readSharing } from './sharing.ts';
import { SharingMenu } from './sharing-menu.tsx';
import { TextFilter } from './text-filter.tsx';

/** Takes filters out of the address and puts others in. */
export type ChangeFilters = (removed: string[], set: Filters, isTyping?: boolean) => void;

interface BarProps {
  filters: Filters;
  error?: unknown;
  names: Names;
  counts: Counts | undefined;
  onChange: ChangeFilters;
  /** Missing if there is nothing to remove. */
  onRemoveAll: (() => void) | undefined;
  removeAllText: string;
  /** The address of the page with this list. */
  path: string;
  hasFocus: boolean;
  /** The menu that is open. A key can open one too. */
  openMenu: MenuName | undefined;
  onOpenMenu: (menu: MenuName | undefined) => void;
}

export type MenuName = 'tag' | keyof typeof menus;

/** The state of one menu, for `ChoiceMenu`. */
const opening = ({ openMenu, onOpenMenu }: BarProps, name: MenuName) => ({
  isOpen: openMenu === name,
  onOpenChange: (isOpen: boolean) => onOpenMenu(isOpen ? name : undefined),
});

function useCounts(list: { id: number; document_count: number }[] | undefined) {
  return useMemo(() => list && new Map(list.map((one) => [one.id, one.document_count])), [list]);
}

function TagMenu(props: BarProps) {
  const { filters, names, counts, onChange } = props;
  const { text } = useLanguage();
  const { choice, names: own } = readTags(filters);
  const write = (next: TagChoice) => onChange(own, writeTags(next));
  const tags = names.tag ?? undefined;
  return (
    <ChoiceMenu
      {...opening(props, 'tag')}
      label={text('title-tags')}
      items={tags}
      counts={useCounts(counts?.selected_tags)}
      stateOf={(id) => tagState(choice, id)}
      chosen={[...choice.chosen, ...choice.excluded]}
      empty={{
        label: text('filter-no-tags'),
        state: choice.isEmpty ? 'chosen' : 'free',
        // With "one of them", the server could not answer for both.
        isDisabled: choice.mode === 'any' && choice.chosen.length > 1,
      }}
      summary={choice.isEmpty ? text('filter-no-tags') : undefined}
      onToggle={(id) => write(toggleTag(choice, id, id === null || !tags ? [] : tagsBelow(id, tags)))}
      onClear={() => write(noTags)}
    >
      {choice.chosen.length > 1 && (
        <ChoiceSwitch
          label={text('filter-tags-mode')}
          value={choice.mode}
          values={[
            { id: 'all', label: text('filter-tags-all') },
            { id: 'any', label: text('filter-tags-any') },
          ]}
          onChange={(mode) => write({ ...choice, mode })}
        />
      )}
    </ChoiceMenu>
  );
}

const menus = {
  correspondent: {
    name: 'column-correspondent',
    empty: 'filter-no-correspondent',
    counts: 'selected_correspondents',
  },
  document_type: { name: 'field-type', empty: 'filter-no-type', counts: 'selected_document_types' },
  storage_path: { name: 'column-path', empty: 'filter-no-path', counts: 'selected_storage_paths' },
} as const satisfies Record<string, { name: MessageId; empty: MessageId; counts: keyof Counts }>;

function OneOfMenu({ field, ...props }: BarProps & { field: keyof typeof menus }) {
  const { filters, names, counts, onChange } = props;
  const { text } = useLanguage();
  const { choice, names: own, replaced } = readOneOf(filters, field);
  const menu = menus[field];
  const write = (next: OneOf) => onChange(replaced ?? own, writeOneOf(field, next));
  const isActive = choice.isEmpty || choice.ids.length > 0;
  const [first] = choice.ids;
  const firstName = first === undefined ? undefined : names[field]?.get(first)?.name;
  const summary = () => {
    if (choice.isEmpty) return text(choice.isNegated ? 'filter-any-value' : menu.empty);
    if (!choice.isNegated) return undefined;
    const isOne = choice.ids.length === 1 && firstName;
    return text('filter-not', { name: isOne ? firstName : String(choice.ids.length) });
  };
  return (
    <ChoiceMenu
      {...opening(props, field)}
      label={text(menu.name)}
      items={names[field] ?? undefined}
      counts={useCounts(counts?.[menu.counts])}
      stateOf={(id) => {
        if (!choice.ids.includes(id)) return 'free';
        return choice.isNegated ? 'excluded' : 'chosen';
      }}
      chosen={choice.ids}
      empty={{
        label: text(menu.empty),
        state: !choice.isEmpty ? 'free' : choice.isNegated ? 'excluded' : 'chosen',
      }}
      summary={summary()}
      onToggle={(id) => write(toggleOneOf(choice, id))}
      onClear={() => write({ ids: [], isEmpty: false, isNegated: false })}
    >
      {isActive && (
        <ChoiceSwitch
          label={text('filter-one-of-mode')}
          value={choice.isNegated ? 'none' : 'one'}
          values={[
            { id: 'one', label: text('filter-one-of') },
            { id: 'none', label: text('filter-none-of') },
          ]}
          onChange={(mode) => write({ ...choice, isNegated: mode === 'none' })}
        />
      )}
    </ChoiceMenu>
  );
}

interface Menu {
  id: string;
  isUsed: boolean;
  menu: ReactNode;
}

/**
 * A small desktop shows the menus in use, and the others on request.
 * A menu that was in use stays when its filter goes, because the focus or the finger is still there.
 */
function Menus({ menus, open, all }: { menus: Menu[]; open: MenuName | undefined; all: boolean }) {
  const { text } = useLanguage();
  const compact = useNarrow('compactList');
  const [isOpen, setOpen] = useState(false);
  const used = menus.filter(({ id, isUsed }) => isUsed || id === open).map(({ id }) => id);
  const [kept, setKept] = useState(used);
  if (used.some((id) => !kept.includes(id))) setKept([...new Set([...kept, ...used])]);
  const isShown = ({ id }: Menu) => all || !compact || isOpen || kept.includes(id);
  const hasButton = compact && !all && (isOpen || !menus.every(isShown));
  return (
    <div className={styles.menus}>
      {menus.filter(isShown).map(({ id, menu }) => (
        <Fragment key={id}>{menu}</Fragment>
      ))}
      {hasButton && (
        <ActionButton
          aria-expanded={isOpen}
          onPress={() => {
            setOpen(!isOpen);
            setKept(used);
          }}
        >
          {text('more-filters')}
          {isOpen ? <UpIcon /> : <DownIcon />}
        </ActionButton>
      )}
    </div>
  );
}

/** All filters of the list. The address has their state. */
export function FilterBar(props: BarProps) {
  const { filters, names, onChange, onRemoveAll, removeAllText, path, hasFocus, openMenu } = props;
  const { text } = useLanguage();
  const myself = useMyself();
  const phone = useNarrow('phone');
  const [expanded, setExpanded] = useState(false);
  const menuOf = (field: keyof typeof menus) => {
    const { names: used } = readOneOf(filters, field);
    return { id: field, used, menu: <OneOfMenu {...props} field={field} /> };
  };
  /** The text field has the query without the periods. They belong to the menu of the dates. */
  const { query: _, ...withoutQuery } = filters;
  const rest = restOf(filters.query);
  const textFilters: Filters = rest.trim() ? { ...withoutQuery, query: rest } : withoutQuery;
  const changeText: ChangeFilters = (removed, { query, ...set }, isTyping) => {
    const isShown = removed.includes('query');
    // An old view can have a query beside another search. The field does not show its words then, so they stay.
    if (!isShown && query === undefined) return onChange(removed, set, isTyping);
    const words = isShown ? query : [rest.trim(), query].filter(Boolean).join(',');
    const next = withRest(filters.query, words ?? '');
    onChange(removed, { ...set, ...(next && { query: next }) }, isTyping);
  };
  const dates = dateNames.flatMap((date) => {
    const { choice, names } = readDate(filters, date);
    return isActive(choice) ? [...names, date] : [];
  });
  const fields = fieldFilters(filters);
  const shown = [
    ...(may(myself, 'view_tag')
      ? [{ id: 'tag', used: readTags(filters).names, menu: <TagMenu {...props} /> }]
      : []),
    ...(may(myself, 'view_correspondent') ? [menuOf('correspondent')] : []),
    ...(may(myself, 'view_documenttype') ? [menuOf('document_type')] : []),
    ...(may(myself, 'view_storagepath') ? [menuOf('storage_path')] : []),
    { id: 'dates', used: dates, menu: <DateMenu filters={filters} onChange={onChange} path={path} /> },
    ...(may(myself, 'view_customfield')
      ? [
          {
            id: 'fields',
            used: fields.names,
            menu: <FieldMenu choice={fields} onChange={onChange} error={props.error} />,
          },
        ]
      : []),
    {
      id: 'sharing',
      used: readSharing(filters).names,
      menu: <SharingMenu filters={filters} names={names} onChange={onChange} />,
    },
  ];
  const used = [...(readText(textFilters)?.names ?? []), ...shown.flatMap((menu) => menu.used)];
  const others = Object.fromEntries(Object.entries(textFilters).filter(([name]) => !used.includes(name)));
  const count = shown.filter((menu) => menu.used.length).length + Object.keys(others).length;
  const show = expanded || openMenu !== undefined;
  return (
    <section className={styles.bar} aria-label={text('filters')}>
      <TextFilter filters={textFilters} onChange={changeText} hasFocus={hasFocus} path={path} />
      {phone && (
        <ActionButton aria-expanded={show} onPress={() => setExpanded(!show)}>
          {text('filters-in-use', { count })}
          {show ? <UpIcon /> : <DownIcon />}
        </ActionButton>
      )}
      {(!phone || show) && (
        <>
          <Menus
            all={phone}
            menus={shown.map(({ used: own, ...menu }) => ({ ...menu, isUsed: own.length > 0 }))}
            open={openMenu}
          />
          <OtherFilters filters={others} names={names} onRemove={(name) => changeText([name], {})} />
          {onRemoveAll && <ActionButton onPress={onRemoveAll}>{removeAllText}</ActionButton>}
        </>
      )}
    </section>
  );
}

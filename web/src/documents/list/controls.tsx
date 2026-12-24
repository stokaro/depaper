import { useState } from 'react';
import { Input, type Selection, TextField, ToggleButton, ToggleButtonGroup } from 'react-aria-components';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { Hint } from '../../parts/hint.tsx';
import {
  BackIcon,
  FieldsIcon,
  ForwardIcon,
  LargeCardsIcon,
  SelectIcon,
  SmallCardsIcon,
  SortIcon,
  TableIcon,
} from '../../parts/icons.tsx';
import { Action, MenuOf, MenuPart } from '../../parts/menu.tsx';
import { useSaveOnTheSide } from '../../preferences/save.ts';
import { usePreference } from '../../start/app.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import { type CustomKey, customKey } from '../custom-fields.ts';
import { fields as builtIn, type FieldId, type Form, forms, useDisplay, useFields } from '../display.ts';
import type { Order, OrderField } from '../list-address.ts';
import { useCustomFields } from '../use-custom-fields.ts';
import styles from './controls.module.css';

const only = (selection: Selection) => (selection === 'all' ? undefined : [...selection][0]);

/** The number of the page can be typed. It counts when the user leaves the field or presses Enter. */
export function Pager({
  page,
  pages,
  onPage,
  isAtEnd = false,
}: {
  /** The list has the control twice, and each needs its own name. */
  isAtEnd?: boolean;
  page: number;
  pages: number;
  onPage: (page: number) => void;
}) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState<string>();
  if (pages < 2) return null;
  const go = () => {
    const wanted = Math.min(Math.max(Number(typed), 1), pages);
    setTyped(undefined);
    if (typed && wanted !== page) onPage(wanted);
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form
    <div
      role="group"
      aria-label={text(isAtEnd ? 'pages-of-list-end' : 'pages-of-list')}
      className={styles.pager}
    >
      <IconButton
        label={text('previous-page')}
        icon={<BackIcon />}
        isDisabled={page <= 1}
        onPress={() => onPage(page - 1)}
      />
      <TextField
        aria-label={text('page')}
        inputMode="numeric"
        value={typed ?? String(page)}
        onChange={(value) => setTyped(value.replace(/\D/g, '').slice(0, 9))}
        onBlur={go}
        onKeyDown={({ key }) => key === 'Enter' && go()}
      >
        <Input className={styles.page} style={{ inlineSize: `${String(pages).length + 2}ch` }} />
      </TextField>
      <span>{text('page-of', { count: pages })}</span>
      <IconButton
        label={text('next-page')}
        icon={<ForwardIcon />}
        isDisabled={page >= pages}
        onPress={() => onPage(page + 1)}
      />
    </div>
  );
}

const orders: Record<OrderField, MessageId> = {
  title: 'column-title',
  correspondent__name: 'column-correspondent',
  created: 'column-created',
  document_type__name: 'column-type',
  archive_serial_number: 'column-serial',
  page_count: 'column-pages',
  storage_path__name: 'column-path',
  owner: 'column-owner',
  num_notes: 'column-notes',
  added: 'column-added',
  modified: 'column-modified',
  score: 'column-score',
};

/** `shown` is the order of the list, also if the user has not chosen one. */
export function SortMenu({
  shown,
  hasRelevance,
  onOrder,
}: {
  shown: Order;
  hasRelevance: boolean;
  onOrder: (order: Order) => void;
}) {
  const { text } = useLanguage();
  const { offered } = useFields();
  const hidden = new Set(
    (Object.keys(builtIn) as FieldId[])
      .filter((id) => !offered.includes(id))
      .flatMap((id) => ('sort' in builtIn[id] ? [builtIn[id].sort as OrderField] : [])),
  );
  const choices = (Object.keys(orders) as OrderField[]).filter(
    (field) => !hidden.has(field) && (field !== 'score' || hasRelevance),
  );
  const direction = shown.descending ? 'descending' : 'ascending';
  const name = text(orders[shown.field] as 'column-title');
  return (
    <MenuOf
      aria-label={text('order')}
      button={
        <ActionButton aria-label={text('order-is', { field: name, direction: text(`order-${direction}`) })}>
          <SortIcon />
          <span className={styles.word}>{name}</span>
          <span aria-hidden="true" className={styles.arrow}>
            {shown.descending ? '▼' : '▲'}
          </span>
        </ActionButton>
      }
    >
      <MenuPart
        title={text('sort-by')}
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[shown.field]}
        onSelectionChange={(keys) => {
          const field = only(keys) as OrderField | undefined;
          if (field) onOrder({ ...shown, field });
        }}
      >
        {choices.map((field) => (
          <Action key={field} id={field}>
            {text(orders[field] as 'column-title')}
          </Action>
        ))}
      </MenuPart>
      <MenuPart
        title={text('direction')}
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[direction]}
        onSelectionChange={(keys) => onOrder({ ...shown, descending: only(keys) === 'descending' })}
      >
        <Action id="ascending">{text('order-ascending')}</Action>
        <Action id="descending">{text('order-descending')}</Action>
      </MenuPart>
    </MenuOf>
  );
}

/** Chooses many documents at once, or nothing. The same actions have keys. */
export function SelectMenu({
  onPage,
  total,
  selected,
  onSelectPage,
  onSelectAll,
  onClear,
}: {
  /** How many documents the page has. */
  onPage: number;
  total: number;
  selected: number;
  onSelectPage: () => void;
  onSelectAll: () => void;
  onClear: () => void;
}) {
  const { text } = useLanguage();
  return (
    <MenuOf
      aria-label={text('select')}
      button={
        <ActionButton aria-label={text('select')}>
          <SelectIcon />
          <span className={styles.word}>{text('select')}</span>
        </ActionButton>
      }
      disabledKeys={[...(total ? [] : ['page', 'all']), ...(selected ? [] : ['nothing'])]}
    >
      <Action id="page" onAction={onSelectPage}>
        {text('select-page-of', { count: onPage })}
      </Action>
      <Action id="all" onAction={onSelectAll}>
        {text('select-all', { count: total })}
      </Action>
      <Action id="nothing" onAction={onClear}>
        {text('select-nothing')}
      </Action>
    </MenuOf>
  );
}

const formParts = {
  table: { name: 'form-table', Icon: TableIcon },
  smallCards: { name: 'form-small-cards', Icon: SmallCardsIcon },
  largeCards: { name: 'form-large-cards', Icon: LargeCardsIcon },
} as const satisfies Record<Form, unknown>;

export function FormSwitch() {
  const { text } = useLanguage();
  const [{ form }, change] = useDisplay();
  return (
    <ToggleButtonGroup
      aria-label={text('form')}
      className={styles.forms ?? ''}
      selectionMode="single"
      disallowEmptySelection
      selectedKeys={[form]}
      onSelectionChange={(keys) => change({ form: only(keys) as Form })}
    >
      {forms.map((id) => {
        const { name, Icon } = formParts[id];
        return (
          <Hint key={id} text={text(name)}>
            <ToggleButton id={id} aria-label={text(name)} className={styles.form ?? ''}>
              <Icon />
            </ToggleButton>
          </Hint>
        );
      })}
    </ToggleButtonGroup>
  );
}

const sizes = [10, 25, 50, 100] as const;

/** The visible fields and the number of documents on a page. */
export function DisplayMenu() {
  const { text } = useLanguage();
  const [, change] = useDisplay();
  const { offered, visible, custom } = useFields();
  const [isOpen, setOpen] = useState(false);
  const fields = [...(useCustomFields(isOpen, undefined).fields?.values() ?? [])];
  const size = usePreference('documentListSize');
  const save = useSaveOnTheSide();
  return (
    <MenuOf
      aria-label={text('display')}
      onOpenChange={setOpen}
      button={
        <ActionButton aria-label={text('display')}>
          <FieldsIcon />
          <span className={styles.word}>{text('display')}</span>
        </ActionButton>
      }
    >
      <MenuPart
        title={text('visible-fields')}
        selectionMode="multiple"
        shouldCloseOnSelect={false}
        selectedKeys={visible}
        onSelectionChange={(keys) => {
          const isVisible = (id: FieldId) => keys === 'all' || keys.has(id);
          const changed = offered.filter((id) => isVisible(id) !== visible.includes(id));
          change({ fields: Object.fromEntries(changed.map((id) => [id, isVisible(id)])) });
        }}
      >
        {offered.map((id) => (
          <Action key={id} id={id}>
            {text(builtIn[id].name)}
          </Action>
        ))}
      </MenuPart>
      {fields.length > 0 && (
        <MenuPart
          title={text('title-custom-fields')}
          selectionMode="multiple"
          shouldCloseOnSelect={false}
          selectedKeys={custom}
          onSelectionChange={(keys) => {
            const isVisible = (key: CustomKey) => keys === 'all' || keys.has(key);
            const changed = fields
              .map(({ id }) => customKey(id))
              .filter((key) => isVisible(key) !== custom.includes(key));
            change({ fields: Object.fromEntries(changed.map((key) => [key, isVisible(key)])) });
          }}
        >
          {fields.map(({ id, name }) => (
            <Action key={id} id={customKey(id)}>
              {name}
            </Action>
          ))}
        </MenuPart>
      )}
      <MenuPart
        title={text('page-size')}
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[size]}
        onSelectionChange={(keys) => save({ documentListSize: only(keys) as (typeof sizes)[number] })}
      >
        {sizes.map((count) => (
          <Action key={count} id={count}>
            {String(count)}
          </Action>
        ))}
      </MenuPart>
    </MenuOf>
  );
}

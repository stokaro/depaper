import { useQuery } from '@tanstack/react-query';
import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import type { CustomField, Document } from '../../api/client.ts';
import { notify } from '../../notices/store.ts';
import { may, type Right } from '../../pages/table.ts';
import { ActionButton, IconButton, RefusableButton } from '../../parts/button.tsx';
import { focusContent } from '../../parts/focus.ts';
import { CrossIcon, DownIcon } from '../../parts/icons.tsx';
import { LaterDialog } from '../../parts/later-dialog.tsx';
import { Action, MenuOf } from '../../parts/menu.tsx';
import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useMyself, usePreference } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import { isChosen } from '../selection/selection.ts';
import type { DocumentSelection } from '../selection/use-selection.ts';
import { BulkAccessDialog } from './access-dialog.tsx';
import styles from './bulk-bar.module.css';
import { BulkMenu, useItems } from './bulk-menu.tsx';
import {
  type BulkMenuName,
  type Change,
  isEmptyPlan,
  kinds,
  linesOf,
  noPlan,
  type Plan,
  sharesOf,
} from './change.ts';
import { clickField, clickTag, withStep } from './plan.ts';
import { selectionQuery } from './request.ts';
import { useSending } from './use-sending.ts';
import { ValuesDialog } from './values-dialog.tsx';

const loadLabelDialog = async () => (await import('../../attributes/label-dialog.tsx')).LabelDialog;
const loadFieldDialog = async () => (await import('../create-field-dialog.tsx')).CreateFieldDialog;

/** The kinds that a user can add here. Storage paths follow with #98. */
const creatable = {
  tag: { right: 'add_tag', labels: 'tags' },
  correspondent: { right: 'add_correspondent', labels: 'correspondents' },
  document_type: { right: 'add_documenttype', labels: 'document_types' },
} as const;

export interface BulkBarProps {
  selection: Pick<DocumentSelection, 'chosen' | 'count' | 'isReady' | 'clear'>;
  /** From `membersOf`. */
  filters: Filters;
  /** The documents of the page. The selection can have others. */
  documents: readonly Document[];
  names: Names;
  /** A key can open a menu too. */
  openMenu: BulkMenuName | undefined;
  onOpenMenu: (menu: BulkMenuName | undefined) => void;
  /** The bar has to stay, also if nothing is selected any more. */
  onHold: (isHeld: boolean) => void;
}

/** The sentences about the change. The language can change while the dialog is open. */
type Lines = (language: Parameters<typeof linesOf>[4]) => string[];

/** What stands above the page. The question has the sentences, and the dialog for values asks for more. */
type Open =
  | { type: 'question'; change: Change; lines: Lines; isShown: boolean }
  | { type: 'values'; fields: CustomField[]; removed: number[]; lines: Lines }
  | { type: 'access' };

/** Whether all buttons fit into one line. The bar must never get a second one, because the rows would move. */
function useFits(bar: RefObject<HTMLElement | null>): boolean {
  const [fits, setFits] = useState(true);
  const needed = useRef(0);
  useLayoutEffect(() => {
    const { current: element } = bar;
    if (!element) return;
    const measure = () => {
      if (!fits) return setFits(element.clientWidth >= needed.current);
      if (element.scrollWidth <= element.clientWidth) return;
      needed.current = element.scrollWidth;
      setFits(false);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  });
  return fits;
}

/** The actions for the selected documents. They stand in the place of the filters. */
export function BulkBar({
  selection,
  filters,
  documents,
  names,
  openMenu,
  onOpenMenu,
  onHold,
}: BulkBarProps) {
  const { text, formats } = useLanguage();
  const myself = useMyself();
  const asksFirst = usePreference('bulk_edit.confirmation_dialogs');
  const appliesOnClose = usePreference('bulk_edit.apply_on_close');
  const { chosen, count, isReady } = selection;

  const bar = useRef<HTMLElement>(null);
  const fits = useFits(bar);
  useLayoutEffect(
    () => () => {
      if (bar.current?.contains(document.activeElement)) focusContent();
    },
    [],
  );
  const buttons = useRef<Partial<Record<BulkMenuName | 'all', HTMLButtonElement | null>>>({});
  const buttonOf = (kind: BulkMenuName) => buttons.current[kind] ?? buttons.current.all ?? null;

  const known = documents.filter(({ id }) => isChosen(chosen, id));
  const refusal = known.some(({ user_can_change }) => !user_can_change) ? text('bulk-no-right') : undefined;
  const isForeign = ({ owner }: Document) => owner !== null && owner !== myself.user.id;
  const accessRefusal =
    refusal ?? (!myself.user.is_superuser && known.some(isForeign) ? text('bulk-not-owner') : undefined);

  const [plan, setPlan] = useState<Plan>(noPlan);
  const [creating, setCreating] = useState<{ kind: BulkMenuName; name: string }>();
  /** The menu whose state is here. It is not open while the dialog for a new entry is. */
  const kind = openMenu ?? creating?.kind;
  const items = useItems(kind, names);
  const state = useQuery({
    ...selectionQuery({ chosen, filters }),
    enabled: kind !== undefined && isReady && refusal === undefined,
    // Each opening begins with the present state.
    gcTime: 0,
  });
  const { shareIn } = sharesOf(kind ?? 'tag', state.data, count);

  const [open, setOpen] = useState<Open>();
  const opener = useRef<HTMLElement>(null);
  const close = () => {
    setOpen(undefined);
    sending.end();
  };
  const sending = useSending(close);
  const { target } = sending;
  const now = isReady ? { chosen, filters, count } : undefined;
  // The list has loaded in between, and the selection was not compared yet.
  if (open && !target && now) sending.setTarget(now);
  const begin = (next: Open) => {
    setOpen(next);
    sending.begin(now);
    // Without a question, the dialog appears only if something goes wrong.
    if (next.type === 'question' && !next.isShown && now) sending.send(next.change, now);
  };

  const closeMenu = () => {
    onOpenMenu(undefined);
    setPlan(noPlan);
  };
  const apply = (kind: BulkMenuName) => {
    opener.current = buttonOf(kind);
    const lines: Lines = (language) => linesOf(kind, plan, items, shareIn, language);
    closeMenu();
    if (isEmptyPlan(plan)) return;
    const { steps, value } = plan;
    const isShown = asksFirst || !now;
    if (kind === 'tag') return begin({ type: 'question', change: { kind, steps }, lines, isShown });
    if (kind !== 'field')
      return begin({ type: 'question', change: { kind, value: value ?? null }, lines, isShown });
    const removed = withStep(steps, 'remove');
    const added = withStep(steps, 'add');
    if (!added.length)
      return begin({ type: 'question', change: { kind, added: new Map(), removed }, lines, isShown });
    const fields = added.flatMap((id) => (items?.get(id) as CustomField | undefined) ?? []);
    begin({ type: 'values', fields, removed, lines });
  };

  const isHeld = open !== undefined || kind !== undefined;
  const hold = useEffectEvent(onHold);
  useEffect(() => {
    hold(isHeld);
    return () => hold(false);
  }, [isHeld]);
  /** A key opens a menu also where the button says no. */
  const refuseMenu = useEffectEvent(() => {
    if (refusal === undefined) return;
    notify({ kind: 'info', text: refusal });
    onOpenMenu(undefined);
  });
  useEffect(() => {
    if (openMenu) refuseMenu();
  }, [openMenu]);

  const menus = (Object.keys(kinds) as BulkMenuName[]).filter((id) => may(myself, kinds[id].right as Right));
  const openAccess = () => begin({ type: 'access' });
  const canCreate = (kind: BulkMenuName) => {
    if (kind === 'field') return may(myself, 'add_customfield');
    return kind in creatable && may(myself, creatable[kind as keyof typeof creatable].right);
  };
  const created = (id: number) => {
    if (kind === 'tag') setPlan({ ...plan, steps: clickTag(plan.steps, id, 'none', names.tag ?? new Map()) });
    else if (kind === 'field') setPlan({ ...plan, steps: clickField(plan.steps, id, 'none') });
    else setPlan({ ...plan, value: id });
  };
  const endCreating = () => {
    onOpenMenu(creating?.kind);
    setCreating(undefined);
  };
  const other = sending.turns
    ? { count: sending.turns, text: text('bulk-other-number', { count: target?.count ?? 0 }) }
    : undefined;
  const lines =
    open && 'lines' in open && open.lines({ text, formats }).map((line) => <p key={line}>{line}</p>);
  /** Nothing can be sent before the number is known, and a change of nothing makes no sense. */
  const isBusy = sending.isBusy || !target?.count;
  const focusOpener = () => (opener.current?.isConnected ? opener.current.focus() : focusContent());
  const creatingLabels =
    creating && creating.kind in creatable
      ? creatable[creating.kind as keyof typeof creatable].labels
      : 'tags';

  return (
    <section ref={bar} className={styles.bar} aria-label={text('bulk-actions')}>
      {fits ? (
        <>
          {menus.map((id) => (
            <RefusableButton
              key={id}
              ref={(button) => {
                buttons.current[id] = button;
              }}
              reason={refusal}
              aria-haspopup="dialog"
              aria-expanded={openMenu === id}
              onPress={() => onOpenMenu(id)}
            >
              {text(kinds[id].name)}
              <DownIcon />
            </RefusableButton>
          ))}
          <RefusableButton reason={accessRefusal} onPress={openAccess}>
            {text('access')}
          </RefusableButton>
        </>
      ) : (
        <MenuOf
          aria-label={text('bulk-actions')}
          button={
            <ActionButton
              ref={(button) => {
                buttons.current.all = button;
              }}
            >
              {text('bulk-confirm')}
              <DownIcon />
            </ActionButton>
          }
          before={accessRefusal && <p className={styles.reason}>{accessRefusal}</p>}
          disabledKeys={[...(refusal ? menus : []), ...(accessRefusal ? ['access'] : [])]}
          onAction={(id) => (id === 'access' ? openAccess() : onOpenMenu(id as BulkMenuName))}
        >
          {[
            ...menus.map((id) => (
              <Action key={id} id={id}>
                {text(kinds[id].name)}
              </Action>
            )),
            <Action key="access" id="access">
              {text('access')}
            </Action>,
          ]}
        </MenuOf>
      )}
      <IconButton label={text('selection-clear')} icon={<CrossIcon />} onPress={selection.clear} />

      {kind && (
        <BulkMenu
          key={kind}
          kind={kind}
          trigger={{ current: buttonOf(kind) }}
          isOpen={openMenu !== undefined && refusal === undefined}
          onClose={() => (appliesOnClose ? apply(kind) : closeMenu())}
          items={items}
          counts={state.data}
          selected={count}
          failure={state.error ? { error: state.error, again: () => void state.refetch() } : undefined}
          plan={plan}
          onPlan={setPlan}
          onApply={() => apply(kind)}
          onCreate={
            canCreate(kind)
              ? (name) => {
                  setCreating({ kind, name });
                  onOpenMenu(undefined);
                }
              : undefined
          }
        />
      )}
      {creating &&
        (creating.kind === 'field' ? (
          <LaterDialog
            load={loadFieldDialog}
            suggested={creating.name}
            isOpen
            onClose={endCreating}
            onCreated={created}
          />
        ) : (
          <LaterDialog
            load={loadLabelDialog}
            kind={creatingLabels}
            suggested={creating.name}
            isOpen
            onClose={endCreating}
            onSaved={created}
          />
        ))}

      {open?.type === 'question' && (
        <RemovalQuestion
          title={text('bulk-question', { count: target?.count ?? count })}
          confirm={text('bulk-confirm')}
          isOpen={open.isShown || sending.turns > 0 || sending.error !== null}
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onConfirm={() => target && sending.send(open.change, target)}
          onClose={close}
          onFocusLost={focusOpener}
        >
          {lines}
        </RemovalQuestion>
      )}
      {open?.type === 'values' && (
        <ValuesDialog
          count={target?.count ?? count}
          fields={open.fields}
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onSend={(added) => target && sending.send({ kind: 'field', added, removed: open.removed }, target)}
          onClose={close}
          onFocusLost={focusOpener}
        >
          {lines}
        </ValuesDialog>
      )}
      {open?.type === 'access' && (
        <BulkAccessDialog
          count={target?.count}
          known={known}
          isBusy={sending.isBusy}
          error={sending.error}
          change={other}
          onSend={(sharing, way) => target && sending.send({ kind: 'access', way, sharing }, target)}
          onClose={close}
        />
      )}
    </section>
  );
}

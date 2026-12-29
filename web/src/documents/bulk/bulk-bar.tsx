import { useQuery } from '@tanstack/react-query';
import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import { ListChanging } from '../../api/all-pages.ts';
import type { Counts, CustomField, Document } from '../../api/client.ts';
import { idsAtOnce } from '../../api/queries.ts';
import { notify } from '../../notices/store.ts';
import { may, type Right } from '../../pages/table.ts';
import { ActionButton, IconButton, RefusableButton } from '../../parts/button.tsx';
import { focusContent } from '../../parts/focus.ts';
import { CrossIcon, DownIcon } from '../../parts/icons.tsx';
import { LaterDialog } from '../../parts/later-dialog.tsx';
import { useIsLong } from '../../parts/loading.tsx';
import { Action, MenuOf } from '../../parts/menu.tsx';
import { type QuestionNews, RemovalQuestion } from '../../parts/removal-question.tsx';
import { ignoreSecondClick } from '../../parts/second-click.ts';
import { useApp, useMyself, usePreference } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import type { Filters } from '../list-address.ts';
import { canMail, mostMailed } from '../mail.ts';
import type { Names } from '../names.ts';
import { isChosen } from '../selection/selection.ts';
import type { DocumentSelection } from '../selection/use-selection.ts';
import { BulkAccessDialog } from './access-dialog.tsx';
import styles from './bulk-bar.module.css';
import { BulkMenu, useItems } from './bulk-menu.tsx';
import {
  type BulkMenuName,
  type Change,
  type Effect,
  effectOf,
  isEmptyPlan,
  kinds,
  linesOf,
  mostNames,
  noPlan,
  type Plan,
} from './change.ts';
import { saveFiles } from './download.ts';
import { useFormChoices, useManualWorkflows } from './manual.ts';
import { mostTurned, type Titles } from './pages.ts';
import { clickField, clickTag } from './plan.ts';
import { selectionQuery, titlesOf, wholeListQuery } from './request.ts';
import { newsFor, useSending } from './use-sending.ts';
import { ValuesDialog } from './values-dialog.tsx';

const loadLabelDialog = async () => (await import('../../attributes/label-dialog.tsx')).LabelDialog;
const loadFieldDialog = async () => (await import('../../custom-fields/field-dialog.tsx')).FieldDialog;
const loadTurnDialog = async () => (await import('./turn-dialog.tsx')).TurnDialog;
const loadJoinDialog = async () => (await import('./join-dialog.tsx')).JoinDialog;
const loadVersions = async () => (await import('./versions-dialog.tsx')).VersionsDialog;
const loadMailDialog = async () => (await import('../mail-dialog.tsx')).MailDialog;
const loadRunWorkflow = async () => (await import('./run-workflow.tsx')).RunWorkflow;
const loadRunZones = async () => (await import('./run-zones.tsx')).RunZones;
const loadReadQuestion = async () => (await import('./read-question.tsx')).ReadQuestion;
const loadDownloadDialog = async () => (await import('./download-dialog.tsx')).DownloadDialog;
const loadBundleDialog = async () => (await import('../../shares/bundle-dialog.tsx')).BundleDialog;
const loadDeleteQuestion = async () => (await import('./delete-question.tsx')).DeleteQuestion;

/** The kinds that a user can add here, besides custom fields. */
const creatable = {
  tag: { right: 'add_tag', labels: 'tags' },
  correspondent: { right: 'add_correspondent', labels: 'correspondents' },
  document_type: { right: 'add_documenttype', labels: 'document_types' },
  storage_path: { right: 'add_storagepath', labels: 'storage_paths' },
} as const;

export interface BulkBarProps {
  selection: Pick<DocumentSelection, 'chosen' | 'count' | 'isReady' | 'clear' | 'choose'>;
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
  /** The list is still the one of the day before, because something is selected. */
  isOld: boolean;
  /** The server has answered to an operation, so the list may load again. */
  onAnswer: () => void;
}

/** What the user wants to apply, with the state of the documents at this moment. */
interface Wish {
  kind: BulkMenuName;
  plan: Plan;
  items: NonNullable<ReturnType<typeof useItems>>;
  counts: Counts;
}

const actionTexts = {
  download: 'download-selected',
  share: 'bundle-share',
  access: 'access',
  mail: 'send-by-mail',
  turn: 'turn',
  join: 'join',
  versions: 'combine-versions',
  read: 'read-again',
  workflow: 'run-workflow',
  zones: 'zones-run',
  delete: 'delete-selected',
} as const;

/** The actions of the last menu. */
type PageAction = keyof typeof actionTexts;

/** What stands above the page. Without a question, a dialog for a wish appears only if something goes wrong. */
type Open = { type: 'wish'; wish: Wish; isShown: boolean } | { type: PageAction };

/** The change for an effect that needs no more entries. */
const changeOf = (effect: Effect): Change => {
  if (effect.kind === 'field') return { ...effect, added: new Map() };
  // The question names descendants even when no selected document carries them yet.
  if (effect.kind === 'tag') return { ...effect, removed: [...effect.removed, ...effect.below] };
  return effect;
};
/** The tree that the question is about. */
const tagsOf = ({ kind, items }: Wish) => (kind === 'tag' ? (items as NonNullable<Names['tag']>) : undefined);
const needsValues = (effect: Effect) => effect.kind === 'field' && effect.added.length > 0;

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
  isOld,
  onAnswer,
}: BulkBarProps) {
  const { text, formats } = useLanguage();
  const { language } = useApp();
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
  const buttons = useRef<Partial<Record<BulkMenuName | 'all' | 'pages', HTMLButtonElement | null>>>({});
  const buttonOf = (kind: BulkMenuName) => buttons.current[kind] ?? buttons.current.all ?? null;

  const known = documents.filter(({ id }) => isChosen(chosen, id));
  // The server would take the documents of the new day, and the user sees the ones of the day before.
  const oldDay = isOld && chosen.isAll ? text('bulk-old-day') : undefined;
  const whyNothing = () => {
    if (oldDay) return oldDay;
    return known.some(({ user_can_change }) => !user_can_change) ? text('bulk-no-right') : undefined;
  };
  const refusal = whyNothing();
  const isForeign = ({ owner }: Document) => owner !== null && owner !== myself.user.id;
  const hasForeign = !myself.user.is_superuser && known.some(isForeign);
  const tooMany = count > mostTurned ? text('turn-too-many', { count: mostTurned }) : undefined;
  /** What the server refuses for sure. It would say so only after the user has chosen everything. */
  const whyNoJoin = () => {
    if (!may(myself, 'add_document')) return text('join-may-not-add');
    if (chosen.isAll) return text('join-whole-list');
    return chosen.ids.size < 2 ? text('join-too-few') : undefined;
  };
  const whyNoDeletion = () => {
    if (!may(myself, 'delete_document')) return text('delete-may-not');
    return hasForeign ? text('delete-not-owner') : undefined;
  };
  const canChange = may(myself, 'change_document');
  const workflows = useManualWorkflows();
  const forms = useFormChoices();
  const refusals: Record<PageAction, string | undefined> = {
    // Whoever can see a document can have its files.
    download: oldDay,
    share: oldDay ?? (chosen.isAll && known.length !== count ? text('bundle-on-page') : undefined),
    access: refusal ?? (hasForeign ? text('bulk-not-owner') : undefined),
    // Nobody needs the right to change a document for this.
    mail: oldDay ?? (count > mostMailed ? text('mail-too-many', { count: mostMailed }) : undefined),
    turn: refusal ?? (hasForeign ? text('turn-not-owner') : tooMany),
    join: refusal ?? whyNoJoin(),
    versions:
      refusal ??
      whyNoDeletion() ??
      (chosen.isAll ? text('combine-filter') : chosen.ids.size < 2 ? text('combine-few') : undefined),
    read: refusal,
    zones: refusal,
    workflow: refusal ?? (hasForeign ? text('run-not-owner') : undefined),
    delete: refusal ?? whyNoDeletion(),
  };
  const isOffered = (id: PageAction) => {
    if (id === 'workflow') return workflows.length > 0;
    if (id === 'zones') return forms.length > 0;
    if (id === 'mail') return canMail(myself);
    if (id === 'share') return may(myself, 'add_sharelinkbundle');
    return canChange || id === 'download';
  };
  const pageActions = (Object.keys(refusals) as PageAction[]).filter(isOffered);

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
  const hasFailed = state.isError && !state.isFetching;
  /** The state is the one of exactly these documents, and nobody has changed one since. */
  const isCounted = isReady && state.isSuccess && !state.isFetching && items !== undefined;
  /** The user has applied the plan, and the state is still on its way. */
  const [isWaiting, setWaiting] = useState(false);
  /** The menu had to stay open once, although the user has closed it. */
  const [hasStayed, setStayed] = useState(false);

  const [open, setOpen] = useState<Open>();
  const opener = useRef<HTMLElement>(null);
  const close = () => {
    // The row underneath selects on pointerdown, before the browser gives us the click count.
    ignoreSecondClick(1000);
    setOpen(undefined);
    sending.end();
  };
  const sending = useSending(close, onAnswer);
  const { target } = sending;
  const now = isReady ? { chosen, filters, count, shown: documents.map(({ id }) => id) } : undefined;
  // The list has loaded in between, and the selection was not compared yet.
  if (open && !target && now) sending.setTarget(now);
  /** The question is about the documents that are in the list now, and not about their number. */
  const isListing =
    open?.type !== 'share' &&
    !!target?.chosen.isAll &&
    !target.ids &&
    (open?.type === 'wish' ? open.isShown : open !== undefined && open.type !== 'download');
  const listed = useQuery({
    ...wholeListQuery(target ?? { chosen: { isAll: false, ids: new Set() }, filters: {}, count: 0 }),
    enabled: isListing,
  });
  if (isListing && listed.data) sending.list(listed.data);
  const isSlow = useIsLong(isListing, 1000);
  /** The titles when the dialog was opened. A document that is deleted meanwhile has no other one. */
  const [titles, setTitles] = useState<Titles>(new Map());
  const begin = (next: Open) => {
    setOpen(next);
    const onPage = new Map(documents.map(({ id, title }) => [id, title ?? '']));
    setTitles(onPage);
    sending.begin(now);
    // Nobody can ask for the title of a document that is gone. So this asks before, also for the other pages.
    const others = chosen.isAll ? [] : [...chosen.ids].filter((id) => !onPage.has(id));
    if (others.length && others.length <= idsAtOnce)
      titlesOf(others).then(
        (more) => setTitles((known) => new Map([...more, ...known])),
        // Then the documents have their numbers.
        () => {},
      );
  };
  const effectIn = ({ kind, plan, items, counts }: Wish, selected: number) =>
    effectOf(kind, plan, items, counts, selected);
  const wish =
    open?.type === 'wish'
      ? {
          ...open.wish,
          counts: sending.counts ?? open.wish.counts,
          items: sending.tags ?? open.wish.items,
        }
      : undefined;
  const effect = wish && effectIn(wish, target?.count ?? count);

  const changePlan = (next: Plan) => {
    setPlan(next);
    setWaiting(false);
    setStayed(false);
  };
  const closeMenu = () => {
    onOpenMenu(undefined);
    changePlan(noPlan);
  };
  const tellNothing = () => notify({ kind: 'info', text: text('bulk-nothing') });
  /** The question and the request need the state of the documents, so they wait for it. */
  const apply = () => {
    if (!isCounted) setWaiting(true);
    else applyNow();
  };
  const applyNow = () => {
    if (!kind || !items || !state.data || !now) return;
    opener.current = buttonOf(kind);
    ignoreSecondClick();
    const wish: Wish = { kind, plan, items, counts: state.data };
    const effect = effectIn(wish, count);
    closeMenu();
    if (!effect) return tellNothing();
    const isShown = asksFirst || needsValues(effect);
    begin({ type: 'wish', wish, isShown });
    if (!isShown) sending.send(changeOf(effect), now, { tags: tagsOf(wish) });
  };
  const applyLater = useEffectEvent(applyNow);
  useEffect(() => {
    if (isWaiting && isCounted) applyLater();
  }, [isWaiting, isCounted]);
  useEffect(() => {
    if (hasFailed) setWaiting(false);
  }, [hasFailed]);
  const applyAndClose = () => {
    if (isEmptyPlan(plan)) return closeMenu();
    if (isCounted) return applyNow();
    if (hasStayed) {
      // Nobody may be caught in a menu.
      closeMenu();
      notify({ kind: 'alarm', text: text('bulk-not-applied') });
      return;
    }
    setStayed(true);
    setWaiting(true);
    if (hasFailed) void state.refetch();
  };

  /** Somebody else has made the change in the meantime, so the question would be empty. */
  const isIdle = wish !== undefined && !effect;
  const endIdle = useEffectEvent(() => {
    close();
    tellNothing();
  });
  useEffect(() => {
    if (isIdle) endIdle();
  }, [isIdle]);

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

  const menus = (Object.keys(kinds) as BulkMenuName[]).filter(
    (id) => canChange && may(myself, kinds[id].right as Right),
  );
  const openPages = (type: PageAction) => {
    ignoreSecondClick();
    opener.current = buttons.current.pages ?? buttons.current.all ?? null;
    begin({ type });
  };
  /** Above the entries, because an entry that does nothing cannot say why. */
  const reasons = [...new Set(pageActions.map((id) => refusals[id]))].map(
    (reason) =>
      reason && (
        <p key={reason} className={styles.reason}>
          {reason}
        </p>
      ),
  );
  const refusedActions = pageActions.filter((id) => refusals[id] !== undefined);
  const pageEntries = pageActions.map((id) => (
    <Action key={id} id={id}>
      {text(actionTexts[id])}
    </Action>
  ));
  const canCreate = (kind: BulkMenuName) => {
    if (kind === 'field') return may(myself, 'add_customfield');
    return kind in creatable && may(myself, creatable[kind as keyof typeof creatable].right);
  };
  const created = (id: number) => {
    if (kind === 'tag')
      changePlan({ ...plan, steps: clickTag(plan.steps, id, 'none', names.tag ?? new Map()) });
    else if (kind === 'field') changePlan({ ...plan, steps: clickField(plan.steps, id, 'none') });
    else changePlan({ ...plan, value: id });
  };
  const endCreating = () => {
    onOpenMenu(creating?.kind);
    setCreating(undefined);
  };
  const { news } = sending;
  /** The question cannot be answered before the page knows its documents. */
  const listing = (): QuestionNews | undefined => {
    if (!isListing) return undefined;
    if (listed.isError && !listed.isFetching)
      return {
        count: -listed.errorUpdateCount,
        text: text(listed.error instanceof ListChanging ? 'bulk-list-changing' : 'bulk-list-unknown'),
        isAlarm: true,
        onRetry: () => void listed.refetch(),
      };
    return isSlow ? { count: 0, text: text('bulk-listing'), isQuiet: true } : undefined;
  };
  const other = newsFor(sending, titles, text) ?? listing();
  const [onlyOne] = target?.count === 1 ? (target.ids ?? (target.chosen.isAll ? [] : target.chosen.ids)) : [];
  const onlyTitle =
    onlyOne === undefined ? undefined : titles.get(onlyOne) || text('untitled', { id: String(onlyOne) });
  const linesWith = (most?: number) =>
    wish && effect
      ? linesOf(effect, wish.items, {
          text,
          formats,
          seesAll: myself.user.is_superuser,
          ...(most && { most }),
        })
      : [];
  const short = linesWith(mostNames);
  const complete = linesWith().filter((line) => !short.includes(line));
  const inLines = (all: string[]) => all.map((line) => <p key={line}>{line}</p>);
  const lines = (
    <>
      {inLines(short)}
      {complete.length > 0 && (
        <details className={styles.names}>
          <summary>{text('bulk-all-names')}</summary>
          {inLines(complete)}
        </details>
      )}
    </>
  );
  /** Nothing can be sent before the number is known, and a change of nothing makes no sense. */
  const isBusy = sending.isBusy || isListing || !target?.count;
  const focusOpener = () => (opener.current?.isConnected ? opener.current.focus() : focusContent());
  const creatingLabels =
    creating && creating.kind in creatable
      ? creatable[creating.kind as keyof typeof creatable].labels
      : 'tags';

  return (
    <section ref={bar} className={styles.bar} aria-label={text(canChange ? 'bulk-actions' : 'bulk-more')}>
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
          <MenuOf
            aria-label={text('bulk-more')}
            button={
              <ActionButton
                ref={(button) => {
                  buttons.current.pages = button;
                }}
              >
                {text('bulk-more')}
                <DownIcon />
              </ActionButton>
            }
            before={reasons}
            disabledKeys={refusedActions}
            onAction={(id) => openPages(id as PageAction)}
          >
            {pageEntries}
          </MenuOf>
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
              {text(canChange ? 'bulk-confirm' : 'bulk-more')}
              <DownIcon />
            </ActionButton>
          }
          before={reasons}
          disabledKeys={[...(refusal ? menus : []), ...refusedActions]}
          onAction={(id) =>
            pageActions.includes(id as PageAction)
              ? openPages(id as PageAction)
              : onOpenMenu(id as BulkMenuName)
          }
        >
          {[
            ...menus.map((id) => (
              <Action key={id} id={id}>
                {text(kinds[id].name)}
              </Action>
            )),
            ...pageEntries,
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
          onClose={appliesOnClose ? applyAndClose : closeMenu}
          items={items}
          counts={state.data}
          selected={count}
          failure={hasFailed ? { error: state.error, again: () => void state.refetch() } : undefined}
          isWaiting={isWaiting}
          plan={plan}
          onPlan={changePlan}
          onApply={apply}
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

      {open?.type === 'wish' && effect && !needsValues(effect) && (
        <RemovalQuestion
          title={text('bulk-question', { count: target?.count ?? count })}
          confirm={text('bulk-confirm')}
          isOpen={open.isShown || news !== undefined || sending.error !== null}
          isBusy={isBusy || sending.isBlocked}
          error={sending.error}
          change={other}
          onConfirm={() => target && wish && sending.send(changeOf(effect), target, { tags: tagsOf(wish) })}
          onClose={close}
          onFocusLost={focusOpener}
        >
          {lines}
        </RemovalQuestion>
      )}
      {wish && effect?.kind === 'field' && needsValues(effect) && (
        <ValuesDialog
          count={target?.count ?? count}
          fields={effect.added.flatMap((id) => (wish.items.get(id) as CustomField | undefined) ?? [])}
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onSend={(added) => target && sending.send({ ...effect, added }, target)}
          onClose={close}
          onFocusLost={focusOpener}
        >
          {lines}
        </ValuesDialog>
      )}
      {open?.type === 'download' && (
        <LaterDialog
          load={loadDownloadDialog}
          count={count}
          isReady={isReady}
          refusal={refusals.download}
          isOpen
          onSend={(download) => {
            const begun = notify({ kind: 'info', text: text('zip-started', { count }) });
            saveFiles({ chosen, filters }, download, (details) => {
              begun();
              notify({ kind: 'alarm', text: language.current().text('zip-failed'), details });
            });
            close();
          }}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'mail' && (
        <LaterDialog
          load={loadMailDialog}
          ids={isListing || !target ? undefined : (target.ids ?? [...target.chosen.ids])}
          count={target?.count ?? count}
          isOpen
          change={other}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'share' && (
        <LaterDialog
          load={loadBundleDialog}
          count={target?.count ?? count}
          ids={
            target &&
            (target.chosen.isAll
              ? target.shown?.filter((id) => isChosen(target.chosen, id))
              : [...target.chosen.ids])
          }
          titles={titles}
          isOpen
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'turn' && (
        <LaterDialog
          load={loadTurnDialog}
          count={target?.count}
          example={known[0]}
          isOpen
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onSend={(degrees) => target && sending.send({ kind: 'turn', degrees }, target)}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'versions' && target && (
        <LaterDialog
          load={loadVersions}
          ids={[...target.chosen.ids]}
          isOpen
          onAnswer={onAnswer}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'join' && target && (
        <LaterDialog
          load={loadJoinDialog}
          ids={[...target.chosen.ids]}
          isOpen
          isBusy={sending.isBusy}
          error={sending.error}
          change={other}
          onSend={(join) => sending.send(join, { ...target, count: join.order.length })}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'zones' && (
        <LaterDialog
          load={loadRunZones}
          choices={forms}
          count={target?.count ?? count}
          isOpen
          isBusy={isBusy || !!refusal}
          error={sending.error}
          change={other}
          onRun={(template) => target && sending.send({ kind: 'zones', template }, target)}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'workflow' && (
        <LaterDialog
          load={loadRunWorkflow}
          choices={workflows}
          count={target?.count ?? count}
          isOpen
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onRun={(workflow, usesFilters) =>
            target && sending.send({ kind: 'workflow', workflow, usesFilters }, target)
          }
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'read' && (
        <LaterDialog
          load={loadReadQuestion}
          count={target?.count ?? count}
          isOpen
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onConfirm={() => target && sending.send({ kind: 'read' }, target)}
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'delete' && (
        <LaterDialog
          load={loadDeleteQuestion}
          count={target?.count ?? count}
          title={onlyTitle}
          isOpen
          isBusy={isBusy}
          error={sending.error}
          change={other}
          onConfirm={() =>
            target &&
            sending.send({ kind: 'delete' }, target, {
              // From now on, these ones are selected and no longer "the whole list". It would also mean the documents
              // that come into the list later.
              onSend: selection.choose,
              title: onlyTitle,
            })
          }
          onClose={close}
          onFocusLost={focusOpener}
        />
      )}
      {open?.type === 'access' && (
        <BulkAccessDialog
          count={isListing ? undefined : target?.count}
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

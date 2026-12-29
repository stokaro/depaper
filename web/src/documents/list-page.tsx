import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  type ReactNode,
  type SyntheticEvent,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { useLocation, useNavigate } from 'react-router';
import { RequestError } from '../api/client.ts';
import { documentsQuery, matchingIds } from '../api/queries.ts';
import { InTour } from '../frame/guide.ts';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { may, type Right } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { focusContent, useFocusStays } from '../parts/focus.ts';
import { useIsHere } from '../parts/here.ts';
import { LaterPart } from '../parts/later-part.tsx';
import { useIsLong } from '../parts/loading.tsx';
import { hasMouse, useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, Message, useFailureText } from '../parts/message.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { Pager } from '../parts/pager.tsx';
import { tagsBelow } from '../parts/tag-tree.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { tellNumber } from '../views/count-views.ts';
import type { View } from '../views/state.ts';
import { type ListPlace, usePlainPlace } from '../views/use-place.ts';
import { ViewMenu } from '../views/view-menu.tsx';
import type { BulkMenuName } from './bulk/change.ts';
import { customKey } from './custom-fields.ts';
import { useDisplay, useFields } from './display.ts';
import {
  clickTag,
  type OneOfField,
  readOneOf,
  readTags,
  toggleOneOf,
  wordsToMark,
  writeOneOf,
  writeTags,
} from './filters/choices.ts';
import { type ChangeFilters, FilterBar } from './filters/filter-bar.tsx';
import { useFreshList } from './fresh-list.ts';
import { ListContext } from './list/context.tsx';
import { DisplayMenu, FormSwitch, SelectMenu, SortMenu } from './list/controls.tsx';
import { useLinkedTitles } from './list/custom.tsx';
import { warningOf } from './list/passages.ts';
import { DocumentTable } from './list/table.tsx';
import {
  filtersFrom,
  hasRelevance,
  membersOf,
  type Order,
  type OrderField,
  orderFrom,
  orderingOf,
  orderOfServer,
  pageFrom,
  searchText,
  unusedFilters,
  withFilters,
  withOrder,
  withoutFilters,
  withPage,
} from './list-address.ts';
import styles from './list-page.module.css';
import { type Names, useNames } from './names.ts';
import { useOldDay } from './old-day.ts';
import { forgetOpened, lastOpened, noteScroll, restoreScroll } from './place.ts';
import { isChosen } from './selection/selection.ts';
import { useHasChoice, useSelection } from './selection/use-selection.ts';
import { useCustomFields } from './use-custom-fields.ts';

/** A list with more documents than this has the pages at its end too. */
const longList = 10;

const loadBulkBar = async () => (await import('./bulk/bulk-bar.tsx')).BulkBar;
const loadGoneEntries = async () => (await import('../views/gone-entries.tsx')).GoneEntries;
const loadCards = async () => (await import('./list/cards.tsx')).DocumentCards;

/** A click on a column title goes from ascending to descending, and then back to the order of the server. */
function nextOrder(order: Order | undefined, field: OrderField): Order | undefined {
  if (order?.field !== field) return { field, descending: false };
  return order.descending ? undefined : { field, descending: true };
}

/** The document of a row or a card, if the user means the row itself and not a control in it. */
function documentOf({ target }: SyntheticEvent): number | undefined {
  if (!(target instanceof Element) || target.closest('a, button, input, label')) return undefined;
  return Number(target.closest('[data-document]')?.getAttribute('data-document')) || undefined;
}

/** What the page of a saved view adds to the list. */
export interface ListView {
  view: View;
  /** The list shows something else than what is saved. */
  isChanged: boolean;
  /** Goes back to the filters of the view. It is missing when the list has them. */
  resetFilters: (() => void) | undefined;
  /** Saves the list in this view. It is missing for a user who may not change the view. */
  save: { run: () => void; isDisabled: boolean } | undefined;
  /** What the user has to know, above the list. */
  notes: (names: Names) => ReactNode;
}

/** The list without a saved view. */
export function PlainListPage() {
  return <DocumentListPage place={usePlainPlace()} />;
}

export function DocumentListPage({ place, shown }: { place: ListPlace; shown?: ListView }) {
  const { text } = useLanguage();
  const { day, number } = useFormats();
  const { address, setAddress, list: search, path } = place;
  const { state } = useLocation();
  const myself = useMyself();
  const navigate = useNavigate();
  const [display, changeDisplay] = useDisplay();
  const { visible, custom } = useFields();
  const pageSize = usePreference('documentListSize');

  const filters = useMemo(() => filtersFrom(address), [address]);
  const order = orderFrom(address);
  const page = pageFrom(address);
  const ordering = orderingOf(filters, order);
  /** A dialog for the selection stays open, also when the last document leaves it. */
  const [isHeld, setHeld] = useState(false);
  const isKept = useHasChoice() || isHeld;
  const question = documentsQuery({ filters, ordering, page, pageSize });
  const queries = useQueryClient();
  const oldDay = useOldDay(filters);
  const old = oldDay(queries.getQueryState(question.queryKey)?.dataUpdatedAt);
  // What the user has selected stays in sight, also when "today" is another day now.
  const [released, setReleased] = useState<string>();
  const isStill = old !== undefined && isKept && released !== old;
  // A question can come before the next look at the clock, and it must not take the selection away.
  const list = useQuery({
    ...question,
    enabled: ({ state }) => !isKept || [undefined, released].includes(oldDay(state.dataUpdatedAt)),
  });
  const { data, error, refetch } = list;
  useEffect(() => {
    if (old !== undefined && !isStill) void refetch();
  }, [old, isStill, refetch]);
  const saved = shown && !shown.isChanged ? shown.view : undefined;
  const { isFetching } = list;
  const askedAt = useRef(0);
  useEffect(() => {
    if (isFetching) askedAt.current = Date.now();
  }, [isFetching]);
  // Also the same number tells something: it is still right.
  const found = isFetching || list.isPlaceholderData || error ? undefined : data?.count;
  useEffect(() => {
    if (saved && found !== undefined) tellNumber(queries, saved, found, askedAt.current);
  }, [queries, saved, found]);
  const documents = data?.results;
  const { names, failed: failedNames } = useNames(documents, list.dataUpdatedAt);
  const { fields, failed: failedFields } = useCustomFields(custom.length > 0, documents, list.dataUpdatedAt);
  const failed = [...failedNames, ...failedFields];
  const columns = useMemo(
    () => [...(fields?.values() ?? [])].filter(({ id }) => custom.includes(customKey(id))),
    [fields, custom],
  );
  const titles = useLinkedTitles(documents, columns);
  useFreshList(filters, list.isPlaceholderData || isStill ? undefined : data);

  // The plain list is the one without a saved view.
  const plain = searchText(withPage(address, 1));
  useEffect(() => {
    if (!shown && display.list !== plain) changeDisplay({ list: plain });
  }, [shown, plain, display.list, changeDisplay]);

  const isHere = useIsHere(path, false);
  const isBeyond = page > 1 && error instanceof RequestError && error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);

  const area = useRef<HTMLDivElement>(null);
  const [returned] = useState(lastOpened);
  useEffect(forgetOpened, []);
  /** Two orders can show different documents of the same search. */
  const members = useMemo(() => membersOf(filters, orderFrom(address)), [filters, address]);
  const selection = useSelection(
    members,
    data && {
      documents: data.results,
      count: data.count,
      question: list.isPlaceholderData ? undefined : JSON.stringify([filters, ordering, page, pageSize]),
      time: list.dataUpdatedAt,
    },
  );
  const isBack = useRef(false);
  const showAgain = (row: HTMLElement | null) => {
    if (!row || !area.current || isBack.current) return;
    isBack.current = true;
    restoreScroll(search, area.current);
    row.scrollIntoView({ block: 'nearest' });
    row.focus({ preventScroll: true });
  };
  useLayoutEffect(() => {
    const element = area.current;
    return () => {
      if (element) noteScroll(search, element);
    };
  }, [search]);
  // Another page of the list, or another list, begins at its top.
  const shownList = useRef(search);
  useLayoutEffect(() => {
    if (shownList.current === search) return;
    shownList.current = search;
    if (area.current) restoreScroll('', area.current);
  }, [search]);

  const changeFilters: ChangeFilters = (removed, set, isTyping = false) => {
    // One search gives one step back, and not one for each word.
    const replace = isTyping && removed.length > 0;
    setAddress((current) => withFilters(current, removed, set), { replace, flushSync: true });
  };
  /** In a view, this goes back to its own filters. Without them, it would show something else than its name says. */
  const removeAll = shown
    ? shown.resetFilters
    : Object.keys(filters).length
      ? () => setAddress(withoutFilters)
      : undefined;
  const removeAllText = text(shown ? 'view-filters-back' : 'remove-filters');
  const title = shown?.view.name ?? text('title-documents');
  const goTo = (next: number) => setAddress((current) => withPage(current, next));
  const filterBy = (kind: OneOfField | 'tag', id: number) => {
    if (kind === 'tag') {
      const { choice, names: own } = readTags(filters);
      changeFilters(own, writeTags(clickTag(choice, id, names.tag ? tagsBelow(id, names.tag) : [])));
      return;
    }
    const { choice, names: own } = readOneOf(filters, kind);
    const start = choice.isNegated || choice.isEmpty ? { ids: [], isEmpty: false, isNegated: false } : choice;
    changeFilters(own, writeOneOf(kind, toggleOneOf(start, id)));
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: `filterBy` depends on nothing else
  const context = useMemo(
    () => ({
      names,
      visible,
      columns,
      titles,
      filters,
      list: search,
      words: wordsToMark(filters),
      onFilter: filterBy,
    }),
    [names, visible, columns, titles, filters, search],
  );

  const isFiltered = Object.keys(filters).length > 0;
  const warning = warningOf(data);
  const isWaiting = list.isPending || list.isPlaceholderData || isBeyond;
  const isLong = useIsLong(isWaiting);
  const { unknown, wrong } = unusedFilters(address);
  const pages = data ? Math.ceil(data.count / pageSize) : 0;
  const status = () => {
    if (isWaiting) return text('loading');
    if (!data) return '';
    if (selection.count) return text('documents-selected', { selected: selection.count, count: data.count });
    return text(isFiltered ? 'document-count-filtered' : 'document-count', { count: data.count });
  };
  const form = {
    documents: documents ?? [],
    selected: selection.keys,
    onSelect: selection.onKeys,
    opened: returned,
    refOf: (id: number) => (id === returned ? showAgain : undefined),
  };
  const open = (id: number | undefined) =>
    id !== undefined && navigate(`/documents/${id}/details`, { state: { list: search } });
  const failureText = useFailureText();
  const tellFailure = (failure: unknown) => notify({ kind: 'alarm', text: failureText(failure) });
  const { chosen, count: chosenCount } = selection;
  const openFirst = async () => {
    const onPage = documents?.find(({ id }) => !chosenCount || isChosen(chosen, id));
    if (onPage && (page === 1 || !chosenCount)) return open(onPage.id);
    // The first one can be on another page of the list.
    const ids = await matchingIds(filters, chosen.isAll ? undefined : [...chosen.ids], ordering);
    if (isHere()) open(ids.find((id) => isChosen(chosen, id)));
  };

  const [openMenu, setOpenMenu] = useState<BulkMenuName>();
  const canChange = may(myself, 'change_document');
  // The tour points at the filters. Leave the selection ready for the user's return.
  const isBulk = !useContext(InTour) && (chosenCount > 0 || isHeld);
  // What had the focus above the list is not there any more, for example the filter before the key for "all".
  useLayoutEffect(() => {
    if (isBulk && document.activeElement?.closest('[inert]')) focusContent();
  }, [isBulk]);
  const menuKey = (
    key: 't' | 'y' | 'u' | 'i',
    menu: Exclude<BulkMenuName, 'field'>,
    right: Right,
    name: string,
  ) =>
    // Without the right to change documents, the bar for selected ones has no menus.
    (canChange || !isBulk) &&
    may(myself, right) && {
      key,
      meaning: text(canChange ? 'key-list-menu' : 'filter-of', { name }),
      run: () => setOpenMenu(menu),
    };
  useKeys(text('title-documents'), [
    {
      key: 'Escape',
      meaning: text('key-list-escape'),
      run: () => (chosenCount ? selection.clear() : removeAll?.()),
    },
    { key: 'a', meaning: text('key-select-all'), run: selection.selectAll },
    { key: 'p', meaning: text('select-page'), run: selection.selectPage },
    { key: 'o', meaning: text('key-open-first'), run: () => void openFirst().catch(tellFailure) },
    menuKey('t', 'tag', 'view_tag', text('title-tags')),
    menuKey('y', 'correspondent', 'view_correspondent', text('column-correspondent')),
    menuKey('u', 'document_type', 'view_documenttype', text('field-type')),
    menuKey('i', 'storage_path', 'view_storagepath', text('column-path')),
    { key: 'Mod+Forward', meaning: text('next-page'), run: () => page < pages && goTo(page + 1) },
    { key: 'Mod+Back', meaning: text('previous-page'), run: () => page > 1 && goTo(page - 1) },
  ]);

  // Many buttons above the list go away with their own click, for example the one that takes all filters away.
  const stays = useFocusStays();
  const isPhone = useNarrow('phone');
  const bar = usePhoneBar(isPhone);
  const pager = data && <Pager page={page} pages={pages} onPage={goTo} />;
  return (
    <div className={styles.page}>
      <PageTitle page={title} />
      <header {...stays} className={styles.top}>
        <div className={styles.heading} data-tour="documents">
          <h1 dir="auto">{title}</h1>
          {shown?.isChanged && <span className={styles.changed}>{text('view-changed')}</span>}
          {/* A screen reader waits with the number until it is the right one. */}
          <p role="status" aria-busy={!selection.isReady && !list.isError}>
            {status()}
          </p>
          {data && !isWaiting && (
            <span className={styles.total} title={status()} aria-hidden="true">
              {chosenCount && !isPhone ? text('selection-count', { count: chosenCount }) : number(data.count)}
            </span>
          )}
          {isPhone && pager}
          <div className={styles.tools}>
            {!isPhone && pager}
            {!filters.more_like_id && (
              <SortMenu
                shown={order ?? orderOfServer(filters)}
                hasRelevance={hasRelevance(filters)}
                columns={columns}
                onOrder={(next) => setAddress((current) => withOrder(current, next))}
              />
            )}
            <SelectMenu
              onPage={data?.results.length ?? 0}
              total={data?.count ?? 0}
              selected={chosenCount}
              onSelectPage={selection.selectPage}
              onSelectAll={selection.selectAll}
              onClear={selection.clear}
            />
            <FormSwitch />
            <DisplayMenu />
            <ViewMenu place={place} shown={shown} names={names} />
          </div>
        </div>
        <div ref={bar} className={styles.actions} data-selected={isBulk || undefined}>
          {/* The filters keep their place. Without it, the rows would move under the pointer. */}
          <div className={styles.filters} inert={isBulk} data-tour="filters">
            <FilterBar
              filters={filters}
              error={error}
              names={names}
              counts={data?.selection_data ?? undefined}
              onChange={changeFilters}
              onRemoveAll={removeAll}
              removeAllText={removeAllText}
              path={path}
              // Who comes with a key wants to go on with keys. In a field, they would only write.
              hasFocus={!returned && !state?.byKey && hasMouse()}
              openMenu={isBulk || openMenu === 'field' ? undefined : openMenu}
              onOpenMenu={setOpenMenu}
            />
          </div>
          {isPhone && isBulk && (
            <span className={styles.number} aria-hidden="true">
              {text('selection-count', { count: chosenCount })}
            </span>
          )}
          {isBulk && (
            <LaterPart
              load={loadBulkBar}
              selection={selection}
              filters={members}
              documents={documents ?? []}
              names={names}
              openMenu={openMenu}
              onOpenMenu={setOpenMenu}
              onHold={setHeld}
              isOld={isStill}
              onAnswer={() => setReleased(old)}
            />
          )}
        </div>
        {shown?.notes(names)}
        {Object.keys(filters).length > 0 && (
          <LaterPart load={loadGoneEntries} waiting={null} place={place} filters={filters} names={names} />
        )}
        {isStill && (
          <Message
            kind="info"
            actions={<ActionButton onPress={() => void refetch()}>{text('new-day-load')}</ActionButton>}
          >
            {text('new-day', { date: day(old) })}
          </Message>
        )}
        {isLong && <Message kind="info">{text('loading-long')}</Message>}
        {unknown.length > 0 && (
          <Message kind="info">{text('unknown-filters', { names: unknown.join(', ') })}</Message>
        )}
        {wrong.length > 0 && (
          <Message kind="info">{text('wrong-filters', { names: wrong.join(', ') })}</Message>
        )}
        {warning && (
          <Message
            kind="info"
            actions={<ActionButton onPress={() => void list.refetch()}>{text('try-again')}</ActionButton>}
          >
            <p>{text('search-incomplete')}</p>
            <p lang="en">{warning}</p>
          </Message>
        )}
        {list.isError && !isBeyond && <Failure error={error} onRetry={() => void list.refetch()} />}
        {selection.error !== undefined && !list.isError && (
          <Failure error={selection.error} onRetry={selection.retry}>
            <p>{text('selection-not-checked')}</p>
          </Failure>
        )}
        {failed.length > 0 && !list.isError && (
          <Failure error={failed[0]?.error} onRetry={() => failed.forEach((query) => void query.refetch())} />
        )}
      </header>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: the rows are the controls, and this is one place for all */}
      <div
        ref={area}
        className={styles.area}
        // Firefox stops with Tab at each area that scrolls. The rows take the keyboard here.
        tabIndex={-1}
        aria-busy={isWaiting}
        onDoubleClick={(event) => open(documentOf(event))}
        onKeyDownCapture={(event) => {
          if (event.key !== 'Enter' || event.ctrlKey || event.metaKey) return;
          const id = documentOf(event);
          if (id === undefined) return;
          event.preventDefault();
          event.stopPropagation();
          open(id);
        }}
      >
        {data && data.count === 0 && !isWaiting && (
          <EmptyState title={text(isFiltered ? 'no-matches' : 'no-documents')}>
            {removeAll && <ActionButton onPress={removeAll}>{removeAllText}</ActionButton>}
            {!isFiltered && <p>{text('no-documents-help')}</p>}
          </EmptyState>
        )}
        {data && data.count > 0 && (
          <ListContext value={context}>
            {display.form === 'table' ? (
              <DocumentTable
                {...form}
                order={filters.more_like_id ? undefined : (order ?? orderOfServer(filters))}
                onOrder={(field) => setAddress((current) => withOrder(current, nextOrder(order, field)))}
              />
            ) : (
              <LaterPart load={loadCards} {...form} isLarge={display.form === 'largeCards'} />
            )}
          </ListContext>
        )}
        {data && data.results.length > longList && pages > 1 && (
          <div className={styles.end}>
            <Pager page={page} pages={pages} onPage={goTo} isAtEnd />
          </div>
        )}
      </div>
    </div>
  );
}

/** The page scrolls as a whole on a phone. Keep its controls in reach without taking room from the list. */
function usePhoneBar(isPhone: boolean) {
  const bar = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = bar.current;
    const main = element?.closest('main');
    if (!isPhone || !element || !main) return;
    let last = main.scrollTop;
    const move = () => {
      const current = Math.max(0, main.scrollTop);
      if (current === last) return;
      const down = current > last && current > (element.previousElementSibling?.clientHeight ?? 0);
      element.toggleAttribute('data-away', down);
      last = current;
    };
    // A keyboard step back can scroll a link just to the top edge, behind the bar.
    const reveal = (event: FocusEvent) => {
      const target = event.target;
      if (!(target instanceof HTMLElement)) return;
      if (!element.parentElement?.nextElementSibling?.contains(target)) return;
      const edge = main.getBoundingClientRect().top + element.offsetHeight + 4;
      const hidden = edge - target.getBoundingClientRect().top;
      if (hidden > 0) main.scrollBy(0, -hidden);
    };
    main.addEventListener('scroll', move);
    main.addEventListener('focusin', reveal);
    return () => {
      main.removeEventListener('scroll', move);
      main.removeEventListener('focusin', reveal);
      element.removeAttribute('data-away');
    };
  }, [isPhone]);
  return bar;
}

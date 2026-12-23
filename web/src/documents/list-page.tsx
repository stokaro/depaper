import { useQuery } from '@tanstack/react-query';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { Selection } from 'react-aria-components';
import { useLocation, useNavigate, useSearchParams } from 'react-router';
import { RequestError } from '../api/client.ts';
import { documentsQuery } from '../api/queries.ts';
import { ActionButton } from '../parts/button.tsx';
import { useIsHere } from '../parts/here.ts';
import { hasMouse } from '../parts/media.ts';
import { EmptyState, Failure, Message } from '../parts/message.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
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
import { DocumentCards } from './list/cards.tsx';
import { ListContext } from './list/context.tsx';
import { DisplayMenu, FormSwitch, Pager, SortMenu } from './list/controls.tsx';
import { warningOf } from './list/passages.ts';
import { DocumentTable } from './list/table.tsx';
import {
  filtersFrom,
  hasRelevance,
  type Order,
  type OrderField,
  orderFrom,
  orderOfServer,
  orderText,
  pageFrom,
  searchText,
  unusedFilters,
  withFilters,
  withOrder,
  withoutFilters,
  withPage,
} from './list-address.ts';
import styles from './list-page.module.css';
import { tagsBelow, useNames } from './names.ts';
import { forgetOpened, lastOpened, noteScroll, restoreScroll } from './place.ts';

/** A list with more documents than this has the pages at its end too. */
const longList = 10;

/** A click on a column title goes from ascending to descending, and then back to the order of the server. */
function nextOrder(order: Order | undefined, field: OrderField): Order | undefined {
  if (order?.field !== field) return { field, descending: false };
  return order.descending ? undefined : { field, descending: true };
}

export function DocumentListPage() {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const { search } = useLocation();
  const navigate = useNavigate();
  const [display, changeDisplay] = useDisplay();
  const { visible } = useFields();
  const pageSize = usePreference('documentListSize');

  const filters = useMemo(() => filtersFrom(address), [address]);
  const order = orderFrom(address);
  const page = pageFrom(address);
  const list = useQuery(documentsQuery({ filters, ordering: order && orderText(order), page, pageSize }));
  const { data, error } = list;
  const documents = data?.results;
  const { names, failed } = useNames(documents, list.dataUpdatedAt);
  useFreshList(filters, list.isPlaceholderData ? undefined : data);

  // The plain list is the one without a saved view.
  const plain = searchText(withPage(address, 1));
  useEffect(() => {
    if (!address.has('view') && display.list !== plain) changeDisplay({ list: plain });
  }, [address, plain, display.list, changeDisplay]);

  const isHere = useIsHere('/documents', false);
  const isBeyond = page > 1 && error instanceof RequestError && error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);

  const area = useRef<HTMLDivElement>(null);
  const [returned] = useState(lastOpened);
  useEffect(forgetOpened, []);
  const [selected, setSelected] = useState<Selection>(() => new Set(returned ? [returned] : []));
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
  const removeAll = () => setAddress(withoutFilters);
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
    () => ({ names, visible, filters, list: search, words: wordsToMark(filters), onFilter: filterBy }),
    [names, visible, filters, search],
  );

  const isFiltered = Object.keys(filters).length > 0;
  const warning = warningOf(data);
  const isWaiting = list.isPending || list.isPlaceholderData || isBeyond;
  const { unknown, wrong } = unusedFilters(address);
  const pages = data ? Math.ceil(data.count / pageSize) : 0;
  const status = () => {
    if (isWaiting) return text('loading');
    if (!data) return '';
    return text(isFiltered ? 'document-count-filtered' : 'document-count', { count: data.count });
  };
  const form = {
    documents: documents ?? [],
    selected,
    onSelect: setSelected,
    refOf: (id: number) => (id === returned ? showAgain : undefined),
    onOpen: (id: number) => navigate(`/documents/${id}/details`, { state: { list: search } }),
  };

  return (
    <div className={styles.page}>
      <PageTitle page={text('title-documents')} />
      <header className={styles.top}>
        <div className={styles.heading}>
          <h1>{text('title-documents')}</h1>
          <p role="status">{status()}</p>
          <div className={styles.tools}>
            {data && <Pager page={page} pages={pages} onPage={goTo} />}
            <SortMenu
              shown={order ?? orderOfServer(filters)}
              hasRelevance={hasRelevance(filters)}
              onOrder={(next) => setAddress((current) => withOrder(current, next))}
            />
            <FormSwitch />
            <DisplayMenu />
          </div>
        </div>
        <FilterBar
          filters={filters}
          names={names}
          counts={data?.selection_data ?? undefined}
          onChange={changeFilters}
          onRemoveAll={removeAll}
          hasFocus={!returned && hasMouse()}
        />
        {address.has('view') && <Message kind="info">{text('saved-view-planned')}</Message>}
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
        {failed.length > 0 && !list.isError && (
          <Failure error={failed[0]?.error} onRetry={() => failed.forEach((query) => void query.refetch())} />
        )}
      </header>
      <div
        ref={area}
        className={styles.area}
        // Firefox stops with Tab at each area that scrolls. The rows take the keyboard here.
        tabIndex={-1}
        aria-busy={isWaiting}
      >
        {data && data.count === 0 && !isWaiting && (
          <EmptyState title={text(isFiltered ? 'no-matches' : 'no-documents')}>
            {isFiltered ? (
              <ActionButton onPress={removeAll}>{text('remove-filters')}</ActionButton>
            ) : (
              <p>{text('no-documents-help')}</p>
            )}
          </EmptyState>
        )}
        {data && data.count > 0 && (
          <ListContext value={context}>
            {display.form === 'table' ? (
              <DocumentTable
                {...form}
                order={order ?? orderOfServer(filters)}
                onOrder={(field) => setAddress((current) => withOrder(current, nextOrder(order, field)))}
              />
            ) : (
              <DocumentCards {...form} isLarge={display.form === 'largeCards'} />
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

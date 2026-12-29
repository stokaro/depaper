import { useQuery } from '@tanstack/react-query';
import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { FileTrigger } from 'react-aria-components';
import { Link } from 'react-router';
import { listState } from '../api/queries.ts';
import { isCustomKey } from '../documents/custom-fields.ts';
import { useNames } from '../documents/names.ts';
import { noteScroll, restoreScroll } from '../documents/place.ts';
import { useCustomFields } from '../documents/use-custom-fields.ts';
import { TourButton } from '../frame/tour-start.tsx';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { DownIcon, GripIcon, UpIcon, UploadIcon } from '../parts/icons.tsx';
import { hasMouse } from '../parts/media.ts';
import { EmptyState, Failure } from '../parts/message.tsx';
import { moved, movedBeside } from '../parts/order.ts';
import { Page } from '../parts/page.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useAppearance, useMyself, usePreference } from '../start/app.tsx';
import { unnoticed } from '../start/failing.ts';
import { useLanguage } from '../text/language.tsx';
import { sidebarOrder } from '../views/manage.ts';
import styles from './dashboard-page.module.css';
import { type Place, type Readiness, type Shown, showing, storedPlaces, storePlace } from './places.ts';
import { Statistics } from './statistics.tsx';
import { useBlocks } from './use-blocks.ts';
import { useDrag } from './use-drag.ts';
import { ViewBlock } from './view-block.tsx';

/** The key of this page for its place while it scrolls. */
const here = 'dashboard';

/** The first page after the sign-in: the saved views that the user has put here, and a place to add documents (#153). */
export function DashboardPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const { title } = useAppearance();
  const { blocks, isWaiting, failure, mayLook } = useBlocks();
  const mayAdd = may(myself, 'add_document');
  const { first_name, username } = myself.user;
  const isEmpty = mayLook && !blocks.length && !isWaiting && !failure;
  const hasNoDocument = !isWaiting && blocks.every(({ answer }) => answer.data?.count === 0);
  const mayCreateView = may(myself, 'add_savedview');
  const welcome = useWelcome({
    needsView: isEmpty && mayCreateView,
    mayNeedDocument: mayAdd && hasNoDocument,
  });

  // Going back from a document shows the same place again.
  const area = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = area.current;
    if (element) restoreScroll(here, element);
    return () => {
      if (element) noteScroll(here, element);
    };
  }, []);
  return (
    <Page title={text('title-dashboard')}>
      <p className={styles.hello} data-tour="dashboard">
        {text('dashboard-hello', { name: first_name || username, archive: title ?? 'Depaper' })}
      </p>
      <div ref={area} className={styles.parts}>
        <div className={styles.views}>
          {welcome}
          {failure && <Failure error={failure.error} onRetry={() => void failure.refetch()} />}
          {isWaiting && <p className="loading">{text('loading')}</p>}
          {blocks.length > 0 && <Blocks blocks={blocks} />}
          {isEmpty && !welcome && (
            <EmptyState title={text('dashboard-no-views')}>
              {mayCreateView && <p>{text('dashboard-no-views-help')}</p>}
              <ViewLinks />
            </EmptyState>
          )}
          {!mayLook && may(myself, 'view_document') && (
            <p>
              <Link to="/documents">{text('open-documents')}</Link>
            </p>
          )}
        </div>
        <div className={styles.side}>
          {mayAdd && <AddDocuments />}
          <Statistics isReady={!isWaiting && blocks.every(({ answer }) => !answer.isPending)} />
        </div>
      </div>
    </Page>
  );
}

function ViewLinks() {
  const { text } = useLanguage();
  return (
    <p>
      <Link to="/documents">{text('open-documents')}</Link>
      {' · '}
      <Link to="/savedviews">{text('dashboard-choose-views')}</Link>
    </p>
  );
}

function Blocks({ blocks }: { blocks: ReturnType<typeof useBlocks>['blocks'] }) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const save = useSaveOnTheSide();
  const stored = usePreference('saved_views.dashboard_views_sort_order');
  const order = blocks.map(({ view }) => view.id);
  /** For screen readers, because the eye sees the new place. */
  const [last, setLast] = useState<number>();
  const change = (id: number, next: number[]) => {
    save({ 'saved_views.dashboard_views_sort_order': sidebarOrder(next, stored) });
    setLast(id);
  };
  const drag = useDrag((id, target) => change(id, movedBeside(order, id, target.id, target.side)));

  // One question for the names of all blocks. An ID without a name asks again only once for all of them.
  const documents = useMemo(() => blocks.flatMap(({ answer }) => answer.data?.results ?? []), [blocks]);
  const loadedAt = Math.max(...blocks.map(({ answer }) => answer.dataUpdatedAt));
  const { names, failed, isLoading: isNaming } = useNames(documents, loadedAt, unnoticed);
  const hasCustom = blocks.some(({ address }) => (address.get('columns') ?? '').split(',').some(isCustomKey));
  const {
    fields,
    failed: failedFields,
    isLoading: isLoadingFields,
  } = useCustomFields(hasCustom, documents, loadedAt, unnoticed);
  const missing = [...failed, ...failedFields];

  const [places] = useState(() => storedPlaces(user.id));
  const [ready, setReady] = useState<ReadonlyMap<number, Readiness>>(new Map());
  const [shown, setShown] = useState<Shown>(new Map());
  const failing = blocks.filter(({ answer }) => answer.error && !answer.data).map(({ view }) => view.id);
  const next = showing(order, shown, ready, failing);
  if (next !== shown) setShown(next);
  const lastView = blocks.find(({ view }) => view.id === last)?.view;
  return (
    <>
      {blocks.map((block, index) => {
        const { id, name } = block.view;
        const isTarget = drag.target?.id === id && drag.dragged !== id;
        return (
          <section
            key={id}
            aria-label={name}
            className={styles.block}
            data-view={id}
            data-dragged={drag.dragged === id || undefined}
            data-target={isTarget ? drag.target?.side : undefined}
            {...drag.place(id)}
          >
            <ViewBlock
              {...block}
              names={names}
              hasNames={!isNaming && !isLoadingFields}
              customFields={fields}
              place={places[id]}
              onPlace={(place: Place) => storePlace(user.id, id, place, order)}
              onReady={(readiness) => setReady((before) => new Map(before).set(id, readiness))}
              isShown={shown.has(id)}
              isHeld={shown.get(id) ?? false}
            >
              {blocks.length > 1 && (
                <>
                  <span
                    className={styles.grip}
                    title={text('order-drag', { title: name })}
                    {...drag.handle(id)}
                  >
                    <GripIcon />
                  </span>
                  <IconButton
                    label={text('order-up', { title: name })}
                    icon={<UpIcon />}
                    isDisabled={index === 0}
                    onPress={() => change(id, moved(order, index, index - 1))}
                  />
                  <IconButton
                    label={text('order-down', { title: name })}
                    icon={<DownIcon />}
                    isDisabled={index === order.length - 1}
                    onPress={() => change(id, moved(order, index, index + 1))}
                  />
                </>
              )}
            </ViewBlock>
          </section>
        );
      })}
      {/* Above the blocks, it would move all of them. */}
      {missing.length > 0 && (
        <Failure error={missing[0]?.error} onRetry={() => missing.forEach((query) => void query.refetch())} />
      )}
      <p className={styles.unseen} role="status">
        {lastView &&
          text('order-moved', {
            title: lastView.name,
            position: order.indexOf(lastView.id) + 1,
            count: order.length,
          })}
      </p>
    </>
  );
}

/** What a new user can do first. It goes away by itself when the user has a document and a view, or for good. */
function useWelcome({ needsView, mayNeedDocument }: { needsView: boolean; mayNeedDocument: boolean }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
  const isOver = usePreference('tour_complete');
  const mayRead = may(useMyself(), 'view_document');
  const isAsking = !isOver && mayNeedDocument && mayRead;
  const { data } = useQuery({
    queryKey: ['documents', 'any'],
    queryFn: () => listState({}),
    enabled: isAsking,
  });
  // Without an answer, nobody knows, and the hint does no harm later.
  const needsDocument = isAsking && data?.count === 0;
  if (isOver || (!needsDocument && !needsView)) return undefined;
  return (
    <section className={styles.welcome} aria-label={text('dashboard-welcome')}>
      <h2>{text('dashboard-welcome')}</h2>
      <ul>
        {needsDocument && <li>{text('dashboard-first-document')}</li>}
        {needsView && (
          <li>
            {text('dashboard-first-view')} {text('dashboard-no-views-help')}
            <ViewLinks />
          </li>
        )}
      </ul>
      <TourButton />
      <ActionButton onPress={() => save({ tour_complete: true })}>
        {text('dashboard-welcome-end')}
      </ActionButton>
    </section>
  );
}

function AddDocuments() {
  const { text } = useLanguage();
  const { uploads } = useApp();
  return (
    <section className={styles.add} aria-label={text('dashboard-add')}>
      <h2>{text('dashboard-add')}</h2>
      <FileTrigger allowsMultiple onSelect={(files) => files && uploads.add([...files])}>
        <ActionButton>
          <UploadIcon />
          {text('dashboard-choose-files')}
        </ActionButton>
      </FileTrigger>
      {hasMouse() && <p>{text('dashboard-drop')}</p>}
    </section>
  );
}

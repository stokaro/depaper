import { useQuery } from '@tanstack/react-query';
import { type FormEvent, useEffect, useId, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { viewsQuery } from '../api/queries.ts';
import { useFields } from '../documents/display.ts';
import { pageFrom, withPage } from '../documents/list-address.ts';
import { useCustomFields } from '../documents/use-custom-fields.ts';
import { may } from '../pages/table.ts';
import { AtEnd } from '../parts/at-end.tsx';
import { ActionButton } from '../parts/button.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsLeaving } from '../parts/here.ts';
import { ListLine } from '../parts/list-line.tsx';
import { Loading } from '../parts/loading.tsx';
import { EmptyState, Failure, Message } from '../parts/message.tsx';
import { OrderList } from '../parts/order-list.tsx';
import { Page } from '../parts/page.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './manage.module.css';
import { hasNewPlaces, isShown, sidebarOf } from './manage.ts';
import type { View } from './state.ts';
import { managePath, useViewsForm, type ViewsForm } from './use-manage.ts';
import { ViewCard } from './view-card.tsx';
import { ViewPicture } from './view-picture.tsx';

const onOnePage = 25;
const none: ReadonlyMap<number, View> = new Map();

/** All saved views. The user changes any number of them, and saves everything together. */
export function ManagePage() {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const { data, error, refetch } = useQuery(viewsQuery);
  const form = useViewsForm(data);
  const formId = useId();
  const isLeaving = useIsLeaving(managePath, false);
  const { preferences } = useApp();
  const { offered } = useFields();
  const { fields: custom } = useCustomFields(true, undefined);
  // The server sorts them by name.
  const views = useMemo(() => [...(data ?? none).values()], [data]);
  const pages = Math.max(Math.ceil(views.length / onOnePage), 1);
  const page = Math.min(pageFrom(address), pages);
  const cards = views.slice((page - 1) * onOnePage, page * onOnePage);
  const goTo = (next: number) => setAddress((current) => withPage(current, next));

  /** The view that the user wants to see, perhaps on another page. */
  const [sought, setSought] = useState<number>();
  const area = useRef<HTMLDivElement>(null);
  const seek = (id: number) => {
    goTo(Math.floor(views.findIndex((view) => view.id === id) / onOnePage) + 1);
    setSought(id);
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: the card can be on the page that opens now
  useEffect(() => {
    const card = sought !== undefined && area.current?.querySelector<HTMLElement>(`[data-view="${sought}"]`);
    if (!card) return;
    setSought(undefined);
    card.scrollIntoView({ block: 'start' });
    card.focus({ preventScroll: true });
  }, [sought, page]);

  const title = text('title-saved-views');
  if (!data)
    return (
      <Page title={title}>{error ? <Failure error={error} onRetry={() => refetch()} /> : <Loading />}</Page>
    );
  const sidebar = sidebarOf(views, form.places, form.stored);
  return (
    <div className={styles.page}>
      <div ref={area} className={styles.area} tabIndex={-1} inert={isLeaving}>
        <Page title={title}>
          {views.length === 0 ? (
            <EmptyState title={text('views-none')}>
              <p>{text('views-none-help')}</p>
              <Link to="/documents">{text('title-documents')}</Link>
            </EmptyState>
          ) : (
            <p className={styles.intro}>{text('views-help')}</p>
          )}
          {error && <Failure error={error} onRetry={() => refetch()} />}
          {form.lost.map((name) => (
            <Message key={name} kind="alarm">
              {text('view-lost', { name })}
            </Message>
          ))}
          <form
            id={formId}
            // While the entries are on their way, a new one would get lost.
            inert={form.isSaving}
            onSubmit={(event: FormEvent) => {
              event.preventDefault();
              form.save();
            }}
            noValidate
          >
            {sidebar.length > 1 && preferences.canSave && (
              <section className={styles.order} aria-labelledby={`${formId}-order`}>
                <h2 id={`${formId}-order`}>{text('views-order')}</h2>
                <p className={styles.hint}>{text('views-order-help')}</p>
                <OrderList
                  label={text('views-order')}
                  entries={sidebar.map(({ id, name, icon }) => ({
                    id,
                    title: name,
                    picture: <ViewPicture name={icon} />,
                  }))}
                  onOrder={form.sort}
                />
              </section>
            )}
            {cards.map((view) => (
              <ViewCard
                key={view.id}
                view={view}
                draft={form.drafts.get(view.id)}
                failure={form.drafts.has(view.id) ? form.failures.get(view.id) : undefined}
                isInSidebar={isShown(form.places, form.stored, 'sidebar', view.id)}
                isOnDashboard={isShown(form.places, form.stored, 'dashboard', view.id)}
                edit={form.edit}
                insist={form.insist}
                show={form.show}
                forget={form.forget}
                offered={offered}
                custom={custom}
              />
            ))}
          </form>
          {pages > 1 && (
            <ListLine isBusy={false} page={page} pages={pages} onPage={goTo}>
              {text('views-number', { count: views.length })}
            </ListLine>
          )}
        </Page>
      </div>
      <SaveBar form={form} views={data} formId={formId} onSeek={seek} />
    </div>
  );
}

/** The buttons for all cards, and what the last save did. */
function SaveBar({
  form,
  views,
  formId,
  onSeek,
}: {
  form: ViewsForm;
  views: ReadonlyMap<number, View>;
  formId: string;
  onSeek: (id: number) => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { preferences } = useApp();
  // "Show the view" goes away with its message.
  const stays = useFocusStays();
  // Nobody needs the buttons who can change nothing here.
  const canChange =
    preferences.canSave ||
    (may(myself, 'change_savedview') && [...views.values()].some((view) => view.user_can_change));
  if (!views.size || (!canChange && !form.hasChanges)) return null;
  const isIdle = !form.hasChanges || form.isSaving;
  const failed = [...form.failures.keys()].flatMap((id) =>
    form.drafts.has(id) ? (views.get(id) ?? []) : [],
  );
  const [first] = failed;
  const count = form.drafts.size;
  const state = () => {
    if (form.isDone) return text('saved');
    if (!form.hasChanges) return '';
    if (!count) return text('views-places-changed');
    return `${text('views-changed-count', { count })} ${hasNewPlaces(form.places) ? text('views-places-changed') : ''}`;
  };
  return (
    <AtEnd
      stays={stays}
      messages={
        <>
          {first && !form.isSaving && (
            <Message
              kind="alarm"
              actions={
                <ActionButton onPress={() => onSeek(first.id)}>{text('views-show-failed')}</ActionButton>
              }
            >
              {text('views-not-saved', { names: failed.map(({ name }) => name).join(', ') })}
            </Message>
          )}
          {form.placesError !== undefined && !form.isSaving && (
            <Failure error={form.placesError}>
              <p>{text('views-places-not-saved')}</p>
            </Failure>
          )}
        </>
      }
    >
      <div className={styles.actions}>
        <ActionButton main type="submit" form={formId} isDisabled={isIdle}>
          {text(form.isSaving ? 'saving' : 'save')}
        </ActionButton>
        <ActionButton isDisabled={isIdle} onPress={form.discard}>
          {text('discard')}
        </ActionButton>
        <p role="status">{state()}</p>
      </div>
    </AtEnd>
  );
}

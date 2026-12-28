import { useQuery } from '@tanstack/react-query';
import { type ReactNode, useEffect } from 'react';
import { useNavigate, useSearchParams } from 'react-router';
import { RequestError } from '../api/client.ts';
import { pageFrom, withPage } from '../documents/list-address.ts';
import { useKeys } from '../keys/use-keys.ts';
import { type ChoiceColumn, ChoiceTable } from '../parts/choice-table.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsHere } from '../parts/here.ts';
import { ListLine } from '../parts/list-line.tsx';
import { Loading } from '../parts/loading.tsx';
import { EmptyState, Failure } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './links-page.module.css';
import { type LinkOrderField, linkOrderFrom, orderingText, withLinkOrder } from './order.ts';
import { isForbidden, type LinksPageQuery } from './requests.ts';

const sizes = ['25', '50', '100'] as const;

/** One tab of the page: a list that is sorted and cut into pages by the server, and looks for news by itself. */
export function LinkList<Item extends { id: number }>({
  list,
  query,
  sortable,
  columns,
  nameOf,
  actions,
  empty,
  children,
}: {
  /** The name of the list in the preferences. */
  list: 'share_links' | 'share_link_bundles';
  query: LinksPageQuery<Item>;
  sortable: readonly LinkOrderField[];
  columns: readonly ChoiceColumn<Item>[];
  nameOf: (item: Item) => string;
  /** The buttons of a row. */
  actions: (item: Item) => ReactNode;
  empty: { title: string; help: string };
  /** The dialogs. They stay when the last row goes away. */
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const navigate = useNavigate();
  const saveOnTheSide = useSaveOnTheSide();
  const { [list]: size } = usePreference('object_list_sizes');
  const page = pageFrom(address);
  const order = linkOrderFrom(address, sortable);
  const answer = useQuery(query({ page, size, ordering: orderingText(order) }));
  const { data, error } = answer;
  const { count = 0, results = [] } = data ?? {};
  const pages = Math.ceil(count / size);
  const stays = useFocusStays('button, a[href]');

  const isHere = useIsHere('/share-links', false);
  const isBeyond = page > 1 && error instanceof RequestError && error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);
  const goTo = (next: number) => setAddress((current) => withPage(current, next));
  useKeys(text('title-share-links'), [
    { key: 'Mod+Forward', meaning: text('next-page'), run: () => page < pages && goTo(page + 1) },
    { key: 'Mod+Back', meaning: text('previous-page'), run: () => page > 1 && goTo(page - 1) },
  ]);

  if (isForbidden(error)) return <Failure error={error} onRetry={() => void answer.refetch()} />;
  const isWaiting = answer.isPending || answer.isPlaceholderData || isBeyond;
  return (
    <div {...stays} ref={stays.ref as never} className={styles.list}>
      {answer.isError && !isBeyond && <Failure error={error} onRetry={() => void answer.refetch()} />}
      {answer.isPending && <Loading />}
      {data && count === 0 && !isWaiting && (
        <EmptyState title={empty.title}>
          <p>{empty.help}</p>
        </EmptyState>
      )}
      {count > 0 && (
        <>
          <div className={styles.size}>
            <SelectField
              label={text('rows-on-page')}
              value={String(size) as '25'}
              groups={[{ title: '', options: sizes.map((id) => ({ id, label: id })) }]}
              onChange={async (next) => {
                // The first page comes first. Otherwise the list asks for a page that does not exist anymore.
                if (page > 1)
                  await navigate({ search: withPage(address, 1).toString() }, { flushSync: true });
                saveOnTheSide({ object_list_sizes: { [list]: Number(next) as 25 } });
              }}
            />
          </div>
          <div className={styles.rows} aria-busy={isWaiting}>
            <ChoiceTable<Item>
              label={text('title-share-links')}
              items={results}
              columns={[
                ...columns,
                {
                  id: 'actions',
                  title: text('labels-actions'),
                  width: 'max-content',
                  cell: actions,
                  hasNoTitle: true,
                  kind: 'actions',
                },
              ]}
              nameOf={nameOf}
              order={{
                column: order.field,
                descending: order.descending,
                onSort: (column) =>
                  setAddress((current) => {
                    const now = linkOrderFrom(current, sortable);
                    return withLinkOrder(current, now, column as LinkOrderField);
                  }),
              }}
            />
          </div>
          <ListLine isBusy={isWaiting} page={page} pages={pages} onPage={goTo}>
            {text('shares-count', { count })}
          </ListLine>
        </>
      )}
      {children}
    </div>
  );
}

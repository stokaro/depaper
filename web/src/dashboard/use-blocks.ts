import { type UseQueryResult, useQueries, useQuery } from '@tanstack/react-query';
import { api, body, type Document } from '../api/client.ts';
import { dashboard, viewsQuery } from '../api/queries.ts';
import type { Form } from '../documents/display.ts';
import { filtersFrom, orderFrom, orderingOf } from '../documents/list-address.ts';
import { useServerDay } from '../documents/server-day.ts';
import { may } from '../pages/table.ts';
import { useInSight } from '../parts/sight.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { unnoticed } from '../start/failing.ts';
import { tellNumber } from '../views/count-views.ts';
import { useShownViews } from '../views/shown-views.ts';
import { savedAddress, type View } from '../views/state.ts';

/** So many documents a view shows here if it says nothing about it. */
const usualNumber = 10;
const usualForm: Form = 'table';
/** The columns of a view that names none. The first two of them are there on a phone too. */
const usualColumns = ['created', 'title', 'tag', 'correspondent'];

export interface Block {
  view: View;
  /** The state of the view as an address, with the form and the columns that it has here. */
  address: URLSearchParams;
  /** The most documents that the block can show. */
  size: number;
}

/** A block stays the same object as long as its view does. Otherwise each move of the mouse would draw all lists again. */
const known = new WeakMap<View, Block>();

function blockOf(view: View): Block {
  const before = known.get(view);
  if (before) return before;
  const { display_mode, display_fields, page_size } = view;
  const address = savedAddress({
    ...view,
    display_mode: display_mode ?? usualForm,
    display_fields: display_fields?.length ? display_fields : usualColumns,
  });
  const block = { view, address, size: page_size || usualNumber };
  known.set(view, block);
  return block;
}

export interface Documents {
  count: number;
  results: Document[];
}

/** The views that the user has put here, each with the state of its question. */
export function useBlocks() {
  const isInSight = useInSight();
  const myself = useMyself();
  const wanted = usePreference('saved_views.dashboard_views_visible_ids');
  const mayLook = may(myself, 'view_savedview') && may(myself, 'view_document');
  const views = useQuery({ ...viewsQuery, enabled: mayLook && wanted.length > 0 });
  const blocks = useShownViews('dashboard').map(blockOf);
  // "Today" is another list tomorrow, and this page can stay open for days.
  const day = useServerDay();
  const answers = useQueries({
    queries: blocks.map(({ view, address, size }) => {
      const filters = filtersFrom(address);
      const ordering = orderingOf(filters, orderFrom(address));
      return {
        queryKey: [dashboard, { filters, ordering, size, day }],
        queryFn: async ({ client, signal }): Promise<Documents> => {
          const start = Date.now();
          const query = {
            ...filters,
            ...(ordering && { ordering }),
            page: '1',
            page_size: size,
            truncate_content: true,
          };
          const answer = body(await api.GET('/api/documents/', { params: { query }, signal }));
          tellNumber(client, view, answer.count, start);
          return answer;
        },
        // A tab in the background asks nothing. What has changed meanwhile comes when somebody looks.
        enabled: isInSight,
        // The block says what is wrong. A message above the page would move all of them.
        meta: unnoticed,
      };
    }),
  }) as UseQueryResult<Documents>[];
  return {
    blocks: blocks.map((block, index) => ({ ...block, answer: answers[index] as UseQueryResult<Documents> })),
    /** The views are on their way, so nobody knows yet what is here. */
    isWaiting: views.isPending && views.isFetching,
    failure: views.isError && !views.data ? views : undefined,
    /** Whether the user could have a view here. */
    mayLook,
  };
}

import type { Myself } from '../api/client.ts';
import { myselfQuery } from '../api/start-queries.ts';
import type { App } from './app.tsx';

/** The newest answer about the user, for code outside of React. */
export const currentMyself = ({ queries, myself }: Pick<App, 'queries' | 'myself'>): Myself =>
  queries.getQueryData(myselfQuery.queryKey) ?? myself;

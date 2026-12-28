import { queryOptions } from '@tanstack/react-query';
import { api, body } from '../api/client.ts';
import type { Configuration, Fields } from './table.ts';

/** An installation has one configuration, and this is its number. */
const path = { id: 1 };

/** Somebody without the right to read it gets only the number after a change. */
const complete = (answer: Configuration | { id: number }) =>
  'settings_in_use' in answer ? answer : readConfiguration();

export async function readConfiguration(): Promise<Configuration> {
  const [configuration] = body(await api.GET('/api/config/'));
  if (!configuration) throw new Error('The server returned no configuration');
  return configuration;
}

export const configurationQuery = queryOptions({
  queryKey: ['configuration'],
  queryFn: readConfiguration,
  // Each opening begins with the present state.
  gcTime: 0,
  staleTime: 0,
});

export const saveConfiguration = async (changes: Partial<Fields>): Promise<Configuration> =>
  // The two fields that the type asks for are only for `PUT`.
  complete(body(await api.PATCH('/api/config/{id}/', { params: { path }, body: changes as Fields })));

/** Nothing removes the logo. */
export const saveLogo = async (file: File | null): Promise<Configuration> => {
  if (!file) {
    const none = { app_logo: null } as never;
    return complete(body(await api.PATCH('/api/config/{id}/', { params: { path }, body: none })));
  }
  const form = new FormData();
  form.append('app_logo', file, file.name);
  const sent = { body: {} as never, bodySerializer: () => form };
  return complete(body(await api.PATCH('/api/config/{id}/', { params: { path }, ...sent })));
};

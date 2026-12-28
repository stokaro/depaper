import type { QueryClient } from '@tanstack/react-query';
import { allPages } from '../api/all-pages.ts';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import type { Request, Template, Zone } from './form.ts';

const query = { user_access: true, full_perms: true };
export const formList = {
  queryKey: ['ocr-templates', 'manage'],
  queryFn: () =>
    allPages(async (page) =>
      body(
        await api.GET('/api/ocr_templates/', { params: { query: { ...page, ...query, ordering: 'name' } } }),
      ),
    ),
};
export const refresh = (client: QueryClient) => client.invalidateQueries({ queryKey: ['ocr-templates'] });
export const readForm = async (id: number): Promise<Template> =>
  body(await api.GET('/api/ocr_templates/{id}/', { params: { path: { id }, query }, signal: answerLimit() }));
export const addForm = async (value: Request) => body(await api.POST('/api/ocr_templates/', { body: value }));
export const changeForm = async (id: number, value: Partial<Request>) =>
  body(await api.PATCH('/api/ocr_templates/{id}/', { params: { path: { id } }, body: value }));
export const removeForm = async (id: number) =>
  void body(await api.DELETE('/api/ocr_templates/{id}/', { params: { path: { id } } }));
export const tryZone = async ({ id, version, zone }: { id: number; version: number; zone: Zone }) =>
  body(
    await api.POST('/api/ocr_templates/test-zone/', {
      params: { query: { version } },
      body: { document: id, zone },
    }),
  );

export async function picture(doc_id: number, page: number, version: number, signal: AbortSignal) {
  return body(
    await api.GET('/api/ocr_templates/document-page-image/{doc_id}/{page}/', {
      params: { path: { doc_id, page }, query: { version } },
      signal,
      parseAs: 'blob',
    }),
  );
}

export function canTurn(form: Template, user: { id: number; is_superuser: boolean }) {
  return user.is_superuser || form.owner === null || form.owner === user.id;
}

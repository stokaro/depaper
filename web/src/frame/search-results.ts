import type { Myself } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import { may } from '../pages/table.ts';
import { downloadAddress } from '../viewer/file.ts';

type Results = components['schemas']['GlobalSearch'];
export const labels = {
  tags: { title: 'title-tags', filter: 'tags__id__all', right: 'tag' },
  correspondents: { title: 'title-correspondents', filter: 'correspondent__id', right: 'correspondent' },
  document_types: { title: 'title-document-types', filter: 'document_type__id', right: 'documenttype' },
  storage_paths: { title: 'title-storage-paths', filter: 'storage_path__id', right: 'storagepath' },
} as const;

export const editors = {
  ...labels,
  users: { title: 'users', right: 'user' },
  groups: { title: 'access-groups', right: 'group' },
  custom_fields: { title: 'title-custom-fields', right: 'customfield' },
  mail_accounts: { title: 'global-search-mail-accounts', right: 'mailaccount' },
  mail_rules: { title: 'global-search-mail-rules', right: 'mailrule' },
  workflows: { title: 'title-workflows', right: 'workflow' },
} as const;

export type EditKind = keyof typeof editors;
export type EditTarget = { kind: EditKind; id: number };
export const isEditKind = (kind: string): kind is EditKind => Object.hasOwn(editors, kind);
export const isLabel = (kind: EditKind): kind is keyof typeof labels => Object.hasOwn(labels, kind);
export const mayEdit = (myself: Myself, kind: EditKind) => may(myself, `change_${editors[kind].right}`);

export type ResultAction = { to: string } | { download: string } | { edit: EditTarget; isDisabled: boolean };

type ResultItem = {
  id: number;
  name: string;
  date?: string;
  actions: ResultAction[];
};

type GroupTitle = (typeof editors)[EditKind]['title'] | 'title-documents' | 'title-saved-views';
export type ResultGroup = { title: GroupTitle; items: ResultItem[] };

type Named = { id: number; name: string; user_can_change?: boolean };

export function resultGroups(results: Results, myself: Myself): ResultGroup[] {
  const canList = may(myself, 'view_document');
  const changes = (kind: EditKind, items: Named[]): ResultGroup => ({
    title: editors[kind].title,
    items: items.map(({ id, name, user_can_change }) => {
      const edit = { edit: { kind, id }, isDisabled: !mayEdit(myself, kind) || user_can_change === false };
      const filter = isLabel(kind) && canList ? [{ to: `/documents?${labels[kind].filter}=${id}` }] : [];
      return { id, name, actions: [...filter, edit] };
    }),
  });
  const groups: ResultGroup[] = [
    {
      title: 'title-documents',
      items: results.documents.map(({ id, title, created }) => ({
        id,
        name: title,
        date: created,
        actions: [{ to: `/documents/${id}/details` }, { download: downloadAddress({ id }) }],
      })),
    },
    {
      title: 'title-saved-views',
      items: results.saved_views.map(({ id, name }) => ({ id, name, actions: [{ to: `/view/${id}` }] })),
    },
    changes('tags', results.tags),
    changes('correspondents', results.correspondents),
    changes('document_types', results.document_types),
    changes('storage_paths', results.storage_paths),
    changes(
      'users',
      results.users.map(({ username, id, is_superuser }) => ({
        id,
        name: username,
        user_can_change: !is_superuser || myself.user.is_superuser,
      })),
    ),
    changes('groups', results.groups),
    changes('custom_fields', results.custom_fields),
    changes('mail_accounts', results.mail_accounts),
    changes('mail_rules', results.mail_rules),
    changes('workflows', results.workflows),
  ];
  return groups.filter(({ items }) => items.length > 0);
}

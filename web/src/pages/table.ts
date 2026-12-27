import type { ReactNode } from 'react';
import type { Myself } from '../api/client.ts';
import {
  BookIcon,
  DashboardIcon,
  DocumentsIcon,
  LinkIcon,
  LogIcon,
  MailIcon,
  PeopleIcon,
  ServerIcon,
  SettingsIcon,
  TagIcon,
  TasksIcon,
  TrashIcon,
  ViewIcon,
  WorkflowIcon,
  ZoneIcon,
} from '../parts/icons.tsx';
import type { MessageId } from '../text/catalog.ts';

/** A global permission by its code, or the flag that opens the technical pages. */
export type Right = `${'view' | 'add' | 'change' | 'delete'}_${string}` | 'staff';

export function may(myself: Myself, right: Right): boolean {
  return right === 'staff' ? myself.user.is_staff === true : myself.permissions.includes(right);
}

/** The texts without placeholders. Every page has one of them as its name. */
export type PageName = Extract<MessageId, `title-${string}`>;

export interface Page {
  /** The part of the address behind the first slash. */
  path: string;
  name: PageName;
  /** One of these rights is enough. Without a list, the page is for everybody. */
  rights?: Right[];
  /** This one is necessary too. */
  alsoNeeds?: Right;
  /** The issue that builds the page. A page without it is ready. */
  planned?: number;
}

export interface MainPage extends Page {
  icon: () => ReactNode;
  group: 'work' | 'manage' | 'administer';
  /** Pages below this one. Its own address leads to the first of them that the user may see. */
  parts?: Page[];
  /** The name in the preference `sidebar.hidden_items`, for an entry that a user can hide. */
  hides?: 'dashboard' | 'saved_views' | 'share_links' | 'workflows' | 'ocr_templates' | 'mail' | 'trash';
}

/**
 * All pages that the navigation leads to, in its order. The addresses are the
 * ones of the reference, because people have bookmarks and printed labels.
 */
export const pages: MainPage[] = [
  { path: 'dashboard', name: 'title-dashboard', icon: DashboardIcon, group: 'work', hides: 'dashboard' },
  {
    path: 'documents',
    name: 'title-documents',
    icon: DocumentsIcon,
    group: 'work',
    rights: ['view_document'],
  },
  {
    path: 'attributes',
    name: 'title-attributes',
    icon: TagIcon,
    group: 'manage',
    rights: ['view_tag', 'view_correspondent', 'view_documenttype', 'view_storagepath', 'view_customfield'],
    parts: [
      { path: 'tags', name: 'title-tags', rights: ['view_tag'] },
      { path: 'correspondents', name: 'title-correspondents', rights: ['view_correspondent'] },
      { path: 'documenttypes', name: 'title-document-types', rights: ['view_documenttype'] },
      { path: 'storagepaths', name: 'title-storage-paths', rights: ['view_storagepath'] },
      { path: 'customfields', name: 'title-custom-fields', rights: ['view_customfield'] },
    ],
  },
  {
    path: 'savedviews',
    name: 'title-saved-views',
    icon: ViewIcon,
    group: 'manage',
    rights: ['view_savedview'],
    hides: 'saved_views',
  },
  {
    path: 'share-links',
    name: 'title-share-links',
    icon: LinkIcon,
    group: 'manage',
    rights: ['view_sharelink', 'view_sharelinkbundle'],
    planned: 219,
    hides: 'share_links',
  },
  {
    path: 'workflows',
    name: 'title-workflows',
    icon: WorkflowIcon,
    group: 'manage',
    rights: ['view_workflow'],
    planned: 168,
    hides: 'workflows',
  },
  {
    path: 'ocr-templates',
    name: 'title-ocr-templates',
    icon: ZoneIcon,
    group: 'manage',
    rights: ['view_ocrtemplate'],
    planned: 220,
    hides: 'ocr_templates',
  },
  {
    path: 'mail',
    name: 'title-mail',
    icon: MailIcon,
    group: 'manage',
    rights: ['view_mailaccount'],
    planned: 169,
    hides: 'mail',
  },
  {
    path: 'trash',
    name: 'title-trash',
    icon: TrashIcon,
    group: 'manage',
    rights: ['delete_document'],
    alsoNeeds: 'view_document',
    hides: 'trash',
  },
  {
    path: 'settings',
    name: 'title-settings',
    icon: SettingsIcon,
    group: 'administer',
    rights: ['change_uisettings'],
  },
  {
    path: 'config',
    name: 'title-configuration',
    icon: ServerIcon,
    group: 'administer',
    rights: ['change_applicationconfiguration'],
    planned: 172,
  },
  {
    path: 'usersgroups',
    name: 'title-users',
    icon: PeopleIcon,
    group: 'administer',
    rights: ['view_user'],
    planned: 170,
  },
  {
    path: 'tasks',
    name: 'title-tasks',
    icon: TasksIcon,
    group: 'administer',
    rights: ['view_paperlesstask'],
    planned: 173,
  },
  {
    path: 'logs',
    name: 'title-logs',
    icon: LogIcon,
    group: 'administer',
    rights: ['staff'],
    planned: 174,
  },
];

export const documentationIcon = BookIcon;

export function isOpen(page: Page, myself: Myself): boolean {
  const { rights, alsoNeeds } = page;
  if (alsoNeeds && !may(myself, alsoNeeds)) return false;
  return rights?.some((right) => may(myself, right)) ?? true;
}

/** What this user can hide in the navigation, in its order. Nobody can hide what is not there without the right for it. */
export const hideable = (
  myself: Myself,
): { id: NonNullable<MainPage['hides']> | 'documentation'; name: PageName | 'documentation' }[] => [
  ...pages.flatMap((page) =>
    page.hides && isOpen(page, myself) ? [{ id: page.hides, name: page.name }] : [],
  ),
  { id: 'documentation', name: 'documentation' },
];

/** Addresses of older versions, below the first slash. */
export const olderAddresses: Record<string, string> = {
  tags: '/attributes/tags',
  correspondents: '/attributes/correspondents',
  documenttypes: '/attributes/documenttypes',
  storagepaths: '/attributes/storagepaths',
  customfields: '/attributes/customfields',
  documentproperties: '/attributes',
  'settings/mail': '/mail',
  'settings/usersgroups': '/usersgroups',
  'settings/savedviews': '/savedviews',
};

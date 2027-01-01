import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { rightCode } from '../dev/profile.ts';
import { dismissedTask } from '../dev/tasks.ts';
import { pages as table } from '../src/pages/table.ts';
import {
  asUser,
  beforeMidnight,
  comeBack,
  expect,
  liveAddress,
  ownArchive,
  ownDocument,
  ownTrash,
  ownUser,
  passMidnight,
  requestsOf,
  showAs,
  test,
  withoutLiveConnection,
} from './test.ts';

/**
 * Everything that the accessibility checks look at. A page of `src/pages/table.ts` comes here by itself. Add
 * what else a page can show, for example a form of its list, to `views`, and each dialog to `dialogs`.
 */

/**
 * While a list or a calendar is open, React Aria hides the rest of the page
 * from screen readers. The checker reports the fields behind it, because it
 * cannot know that Tab closes the list first. A test shows that it does.
 */
const behindOpenChoices = ['^aria_hidden_nontabbable:'];

/** On a phone, a page can have a button or a menu in front of what a wider window shows at once. */
const isNarrow = (page: Page) => (page.viewportSize()?.width ?? 0) < 768;

export interface View {
  name: string;
  prepare: (page: Page) => Promise<void>;
  accepted?: string[];
  /** Opens it again in a window of another size, if its button can be out of sight now. */
  again?: (page: Page) => Promise<void>;
}

async function openProfile(page: Page) {
  await ownArchive(page);
  await page.goto('dashboard');
  await page.getByRole('button', { name: /your account/ }).click();
  await page.getByRole('menuitem', { name: 'Your account' }).click();
  await expect(page.getByLabel('First name')).toHaveValue('Anna');
}

const all = table.flatMap(({ parts, ...page }) =>
  parts ? parts.map((part) => ({ ...part, path: `${page.path}/${part.path}` })) : [page],
);
const planned = all.filter((page) => page.planned);

/** The addresses that `src/pages/router.tsx` has besides the table. One that only leads on has no page. */
const others: Record<string, string | undefined> = {
  'signed-in': 'signed-in',
  'documents/:id/:section?': 'documents/12/details',
  'asn/:number': undefined,
  'view/:id': 'view/1',
  'settings/:section?': 'settings/general',
  'config/:section?': 'config/general',
  'documentproperties/:section': undefined,
  '404': '404',
  parts: 'parts',
  '*': undefined,
};

/** Paths in the router that nobody has added to `others`. */
export function unknownPaths(): string[] {
  const router = readFileSync(new URL('../src/pages/router.tsx', import.meta.url), 'utf8');
  const paths = [...router.matchAll(/path: '([^']+)'|pageRoute\([^\n]*, '([^']+)'\)/g)];
  return paths
    .map(([, own, ofPage]) => own ?? ofPage ?? '')
    .filter((path) => path !== 'view' && !(path in others));
}

/** The addresses of all pages. */
export const addresses = [
  ...all.map(({ path }) => path),
  ...Object.values(others).filter((address) => address !== undefined),
  'documents/12/content',
  'documents/12/preview',
  'documents/12/history',
  'documents/12/metadata',
  'settings/documents',
  'settings/permissions',
  'settings/notifications',
  'config/ocr',
  'config/barcodes',
  'config/ai',
];

/**
 * All planned pages are the same page with another name. One of them stands for all in the slow checks. The
 * settings begin with their first part.
 */
export const differentAddresses = addresses.filter(
  (address) =>
    !planned.slice(1).some(({ path }) => path === address) &&
    !/^view\/|^(settings|config)\/general$/.test(address),
);

/** Up to 30 documents. Each has another title, because two links with one name have to lead to the same place. */
async function differentTitles(page: Page): Promise<number[]> {
  const answer = await page.request.get('api/documents/?page_size=400&fields=id,title');
  const { results }: { results: { id: number; title: string }[] } = await answer.json();
  return [...new Map(results.map(({ id, title }) => [title, id])).values()].slice(0, 30);
}

/**
 * A list with a second page, in which each document has another title. The controls of a document have its title
 * in their names, and the invented archive has many documents with the same one.
 */
export async function openList(page: Page, settings: object = {}): Promise<void> {
  const ids = await differentTitles(page);
  const shown = { documentListSize: 25, ...settings };
  await asUser(page, { settings: shown });
  await page.goto(`documents?id__in=${ids.join()}`);
  await expect(page.locator('[data-document]')).toHaveCount(shown.documentListSize);
}

async function openFilter(page: Page, name: RegExp) {
  const filters = page.getByRole('region', { name: 'Filters' });
  const button = filters.getByRole('button', { name });
  const more = filters.getByRole('button', { name: /^(More filters|Filters)/ });
  await expect(button.or(more).first()).toBeVisible();
  if (!(await button.isVisible())) await more.click();
  await button.click();
}

/** Opens a page and waits for what it shows. */
export async function openPage(page: Page, address: string): Promise<void> {
  if (address === 'documents') return openList(page);
  await page.goto(address);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.locator('main [aria-busy=true]')).toHaveCount(0);
  if (address.startsWith('documents/'))
    await expect(
      page.locator('[data-page-ready], .textLayer, form, main li time, main dd').first(),
    ).toBeAttached();
}

const parts: View[] = [
  {
    name: 'the common parts',
    prepare: async (page) => {
      await page.goto('parts');
      await page.getByRole('button', { name: 'Show an alarm' }).click();
      await expect(page.getByRole('alertdialog')).toBeVisible();
    },
  },
  {
    name: 'the user menu',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('dashboard');
      await page.getByRole('button', { name: /your account/ }).click();
      await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
    },
  },
  {
    name: 'the list of notifications',
    prepare: async (page) => {
      await asUser(page, { permissions: ['view_uisettings'] });
      await page.goto('documents');
      await page.getByRole('button', { name: /^Notifications/ }).click();
      await expect(page.getByRole('dialog', { name: 'Notifications' })).toBeVisible();
    },
  },
  {
    name: 'the list of uploads',
    prepare: async (page) => {
      await ownUser(page.context());
      await page.goto('dashboard');
      const chooser = page.waitForEvent('filechooser');
      await page.getByRole('button', { name: 'Upload files' }).click();
      const files = ['letter.pdf', 'program.bin', 'damaged scan.pdf'].map((name) => ({
        name,
        mimeType: 'application/pdf',
        buffer: Buffer.from(`${name} ${Math.random()}`),
      }));
      await (await chooser).setFiles(files);
      await expect(page.getByRole('region', { name: 'Import status' }).getByRole('status')).toHaveText(
        /\W*2\W* failed, \W*1\W* done$/,
      );
    },
  },
  {
    name: 'the tasks after somebody has uploaded a file twice',
    prepare: async (page) => {
      await page.route(/\/api\/tasks\/\?/, async (route) => {
        const answer = await (await route.fetch()).json();
        const { task_type, input_data, date_created } = answer.results[0] ?? {};
        const same = { task_type, input_data, date_created };
        const results = answer.results.map((one: object, index: number) =>
          index < 2 ? { ...one, ...same } : one,
        );
        await route.fulfill({ json: { ...answer, results } });
      });
      await page.goto('tasks');
      await expect(page.getByRole('group', { name: /number \W*2\W*$/ }).first()).toBeVisible();
    },
  },
  {
    name: 'the navigation with icons only, and the one of a phone',
    prepare: async (page) => {
      await asUser(page, { settings: { slim_sidebar: true } });
      await page.goto('dashboard');
      await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
      const menu = page.getByRole('button', { name: 'Open the navigation' });
      if (await menu.isVisible()) await menu.click();
      await expect(page.getByRole('navigation').getByRole('link', { name: 'Documents' })).toBeVisible();
    },
  },
];

/** One value for each kind of custom field of dev/archive.ts. */
export const allValues = [
  { field: 1, value: 'K-1' },
  { field: 2, value: 'The first line\nand the second one' },
  { field: 3, value: 'https://example.test/contract' },
  { field: 4, value: '9999-12-31' },
  { field: 5, value: true },
  { field: 6, value: 48_211 },
  { field: 7, value: 12.75 },
  { field: 8, value: 'EUR99.90' },
  { field: 9, value: [2, 3] },
  { field: 10, value: 'payment-2' },
];

/** Documents of dev/archive.ts that have some custom fields, with links to documents of different titles. */
const withFields = [17, 34, 51, 85];

/** Shows the list in this form with all custom fields, as if the user had chosen them before. */
export async function showCustom(page: Page, form: 'table' | 'smallCards' | 'largeCards'): Promise<void> {
  const fields = Object.fromEntries(allValues.map(({ field }) => [`custom_field_${field}`, true]));
  await page.addInitScript(
    (display) => localStorage.setItem('depaper /paperless/ 1 documents', JSON.stringify(display)),
    { form, fields: { ...fields, tag: false, storagepath: false, note: false, shared: false } },
  );
}

/** A document of an own archive with notes of each kind. */
async function openNotes(page: Page): Promise<void> {
  await ownArchive(page);
  const styled = [
    '**Paid** in *part*, ~~not yet~~ `ASN 42`, [see](https://example.test/a)',
    '# A heading\n\n1. One\n   - Two\n\n- [x] done\n- [ ] open\n\n> Quoted\n\n---\n\n```\na long line of code that is wider than the window of a phone, and wider than the column\n```',
    `${'A long note. '.repeat(400)}`,
  ];
  for (const note of styled)
    await page.request.post('api/documents/101/notes/', { data: { note, format: 'markdown' } });
  const plain = { note: `As it was typed\n  ${'w'.repeat(200)}`, format: 'plain' };
  await page.request.post('api/documents/101/notes/', { data: plain });
  await page.goto('documents/101/notes');
  await expect(page.locator('[data-note]')).toHaveCount(4);
}

const documentViews: View[] = [
  {
    name: 'the notes of a document',
    prepare: openNotes,
  },
  {
    name: 'the preview of a note that got no answer',
    prepare: async (page) => {
      await openNotes(page);
      await page
        .getByRole('textbox', { name: 'New note' })
        .fill('**Bold** and [a link](https://example.test/)');
      await page.route('**/notes/', (route) => route.fulfill({ status: 504 }));
      await page.getByRole('button', { name: 'Add note' }).click();
      await expect(page.getByText(/^The server did not answer, so nobody knows yet/)).toBeVisible();
      await page.getByRole('radio', { name: 'Preview' }).click();
      await expect(page.locator('strong').getByText('Bold')).toBeVisible();
    },
  },
  {
    name: 'a note of somebody who has lost the right to add it',
    prepare: async (page) => {
      const document = ['view', 'change'].map((action) => `${action}_document`);
      await asUser(page, { permissions: ['view_uisettings', 'view_note', 'add_note', ...document] });
      await openNotes(page);
      await page.getByRole('textbox', { name: 'New note' }).fill('**Bold** and a long text');
      const set_permissions = { view: { users: [1], groups: [] }, change: { users: [], groups: [] } };
      await page.request.patch('api/documents/101/', { data: { owner: 3, set_permissions } });
      await comeBack(page);
      await expect(page.getByText(/^You cannot add notes to this document anymore/)).toBeVisible();
    },
  },
  {
    name: 'a history with private and long values',
    prepare: async (page) => {
      const change = (id: number, changes: object, actor: object | null = null) => ({
        id,
        timestamp: '2026-10-12T08:00:00Z',
        action: 'update',
        actor,
        changes,
      });
      await page.route('**/api/documents/12/history/', (route) =>
        route.fulfill({
          json: [
            change(
              5,
              { correspondent: ['None', '4711'], title: ['a', 'w'.repeat(200)] },
              { id: 7, username: '' },
            ),
            change(4, { tags: { type: 'm2m', operation: 'add', objects: ['Car'], hidden: 2 } }),
            change(3, { custom_fields: { type: 'custom_field', field: '', value: '' } }),
            change(2, { 'Note Added': ['None', 4] }, { id: 1, username: 'anna' }),
            ...Array.from({ length: 60 }, (_, index) => change(100 + index, { title: ['a', `b ${index}`] })),
          ],
        }),
      );
      await page.goto('documents/12/history');
      await expect(page.getByRole('button', { name: /^Show older entries/ })).toBeVisible();
    },
  },
  {
    name: 'the file data with barcodes and properties',
    prepare: async (page) => {
      await page.route('**/api/documents/12/metadata/?version=12', async (route) => {
        const answer = await (await route.fetch()).json();
        const barcodes = [
          { page: 1, format: 'QR', value: 'ASN00042' },
          { page: 2, format: 'CODE128', value: `https://example.test/${'w'.repeat(200)}` },
        ];
        const archive = {
          has_archive_version: true,
          archive_checksum: 'b'.repeat(64),
          archive_media_filename: `2026/${'w'.repeat(150)}.pdf`,
          archive_size: 12_345,
          archive_metadata: answer.original_metadata,
        };
        await route.fulfill({ json: { ...answer, ...archive, barcodes } });
      });
      await page.goto('documents/12/metadata');
      await page.getByText('Properties inside the original').click();
      await expect(page.getByRole('table', { name: 'Barcodes' })).toBeVisible();
    },
  },
  {
    name: 'the suggestions for a document that do not fit beside their field',
    prepare: async (page) => {
      const none = { correspondents: [], document_types: [], storage_paths: [], dates: [] };
      const json = { ...none, tags: [2, 3, 4, 5, 6, 7, 8] };
      await page.route('**/api/documents/12/suggestions/', (route) => route.fulfill({ json }));
      await page.goto('documents/12/details');
      await page.locator('[data-field="tags"] button[aria-haspopup="true"]').first().click();
      await expect(page.getByRole('menuitem').first()).toBeVisible();
    },
  },
  {
    name: 'the duplicates of a document',
    prepare: async (page) => {
      const duplicate_documents = [
        { id: 13, title: 'The same again', deleted_at: null },
        { id: 14, title: 'w'.repeat(120), deleted_at: '2026-10-12T08:00:00Z' },
      ];
      await page.route(requestsOf(12), async (route) => {
        const answer = await (await route.fetch()).json();
        await route.fulfill({ json: { ...answer, duplicate_documents } });
      });
      await page.goto('documents/12/duplicates');
      await expect(page.getByRole('link', { name: 'The same again' })).toBeVisible();
    },
  },
  {
    name: 'the document list as a table',
    prepare: async (page) => {
      await showAs(page, 'table');
      await openList(page);
      await page
        .locator('[data-document]')
        .nth(1)
        .click({ position: { x: 3, y: 12 } });
    },
  },
  {
    name: 'the document list with large cards',
    prepare: async (page) => {
      await showAs(page, 'largeCards');
      await openList(page);
      await page
        .locator('[data-document]')
        .nth(1)
        .click({ position: { x: 3, y: 12 } });
    },
  },
  {
    name: 'the dates of a card',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await showAs(page, 'largeCards');
      await openList(page);
      await page
        .getByRole('button', { name: /, dates of / })
        .first()
        .click();
      await expect(page.getByRole('dialog', { name: 'Dates' })).toBeVisible();
    },
    again: async (page) => {
      const button = await page.locator('[data-document] button[aria-expanded="true"]').elementHandle();
      await page.keyboard.press('Escape');
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await button?.scrollIntoViewIfNeeded();
      await button?.click();
      await expect(page.getByRole('dialog')).toBeVisible();
    },
  },
  {
    name: 'the words for the end of a query',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents?query=piano');
      await expect(page.locator('[data-document]').first()).toBeVisible();
      const field = page.getByRole('combobox', { name: 'Full text' });
      await field.press('End');
      await field.pressSequentially(' tun');
      await expect(page.getByRole('option', { name: 'tuning' })).toBeVisible();
      // With a finger, React Aria shows the list a moment later, when the keyboard is on the screen.
      await expect(page.getByRole('listbox').locator('..')).toHaveCSS('opacity', '1');
    },
  },
  {
    name: 'the open filter by custom fields',
    prepare: async (page) => {
      const query = '["AND",[[8,"gte","10.00"],[5,"exact",true]]]';
      await page.goto(`documents?${new URLSearchParams({ custom_field_query: query })}`);
      await openFilter(page, /^Custom fields/);
      const panel = page.getByRole('dialog', { name: 'Custom fields' });
      await expect(panel.getByRole('textbox', { name: 'Amount' })).toHaveValue('10.00');
    },
  },
  {
    name: 'the open filter by tags',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await openList(page);
      await openFilter(page, /^Tags/);
      await expect(page.getByRole('option').first()).toBeVisible();
    },
  },
  {
    name: 'the open menu for the dates, with a period and days, and another day on the server',
    prepare: async (page) => {
      // The browser of these tests is in Auckland, where a day begins first.
      await page.clock.install({ time: new Date('2026-03-10T17:00:00Z') });
      const both =
        'query=created:"previous quarter"&created__date__gte=2026-02-01&created__date__lte=2026-01-01';
      await page.goto(`documents?${encodeURI(both)}`);
      await openFilter(page, /^Dates/);
      await expect(page.getByText('The period and the days below count together.')).toBeVisible();
      await expect(page.getByText(/The server counts the days in the time zone/)).toBeVisible();
    },
  },
  {
    name: 'the open menu for the owner',
    prepare: async (page) => {
      await page.goto(`documents?owner__id__in=2,3&id__in=${await differentTitles(page)}`);
      await openFilter(page, /^Owner/);
      await expect(page.getByRole('radio', { name: /^Owner: / })).toBeChecked();
    },
  },
  {
    name: 'a list of the day before with selected documents',
    prepare: async (page) => {
      await ownArchive(page);
      // Two minutes in one moment look like a lost connection, and the page would load the list again.
      await withoutLiveConnection(page);
      await page.clock.install({ time: beforeMidnight });
      const ids = await differentTitles(page);
      // The invented archive ends in 2026, and the server has the real year.
      const created = new Date().toISOString().slice(0, 10);
      for (const id of ids.slice(0, 3))
        await page.request.patch(`api/documents/${id}/`, { data: { created } });
      await page.goto(`documents?query=${encodeURIComponent('created:"this year"')}&id__in=${ids}`);
      await expect(page.locator('[data-document]').first()).toBeVisible();
      await page.evaluate(() => (globalThis.document.activeElement as HTMLElement | null)?.blur());
      await page.keyboard.press('a');
      await passMidnight(page);
      await expect(page.getByText(/The list still shows the documents of/)).toBeVisible();
    },
  },
  {
    name: 'the question before a choice of a custom field goes away',
    prepare: async (page) => {
      await page.goto('attributes/customfields');
      // A phone has no button beside the name.
      await page.getByRole('button', { name: 'Payment', exact: true }).click();
      await page.getByRole('button', { name: /^Remove the choice \W*Paid/ }).click();
      await expect(page.getByRole('group', { name: 'Remove this choice?' })).toBeVisible();
    },
  },
  {
    name: 'the rights of a user in a group, with a question about the code and a reason of the server',
    prepare: async (page) => {
      await ownArchive(page);
      await page.request.patch('api/users/3/', { data: { groups: [1, 2] } });
      await page.goto('usersgroups');
      await page.getByRole('button', { name: 'office', exact: true }).click();
      await page.getByRole('textbox', { name: 'User name' }).fill('anna');
      await page.getByRole('button', { name: 'Save', exact: true }).press('Enter');
      await expect(page.getByText('Another user has this name.')).toBeVisible();
      await page.getByRole('button', { name: 'Turn the code off' }).click();
      await expect(page.getByText(/^Only do this if/)).toBeVisible();
    },
  },
  {
    name: 'the own profile with a new password, a shown token and the setup of an app',
    prepare: async (page) => {
      await openProfile(page);
      await page.getByLabel('Mail address', { exact: true }).fill('anna@example.org');
      await page.getByLabel('New password', { exact: true }).fill('a long new password');
      await page.getByLabel('Password again').fill('another one');
      await page.getByRole('button', { name: 'Show', exact: true }).press('Enter');
      await page.getByRole('button', { name: 'Create a new token' }).press('Enter');
      await page.getByRole('button', { name: 'Set it up' }).press('Enter');
      await page.getByLabel('Code from the app').fill('000000');
      await page.keyboard.press('Enter');
      await expect(page.getByText(/^This code is not right/)).toBeVisible();
    },
  },
  {
    name: 'the own profile with recovery codes',
    prepare: async (page) => {
      await openProfile(page);
      await page.getByRole('button', { name: 'Set it up' }).press('Enter');
      await page.getByLabel('Code from the app').fill(rightCode);
      await page.keyboard.press('Enter');
      await expect(page.getByRole('list', { name: 'Recovery codes' })).toBeVisible();
    },
  },
  {
    name: 'the own account of a superuser who gives the rank away',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('usersgroups');
      await page.getByRole('button', { name: 'anna', exact: true }).click();
      await page.getByRole('checkbox', { name: 'Superuser' }).press('Space');
      await expect(page.getByText('only somebody else can give them back')).toBeVisible();
    },
  },
  {
    name: 'the users for somebody with few rights',
    prepare: async (page) => {
      const permissions = ['view_uisettings', 'view_user', 'change_user', 'delete_user'];
      await asUser(page, { id: 50, permissions });
      await page.goto('usersgroups');
      await expect(page.getByRole('row', { name: /anna/ })).toBeVisible();
    },
  },
  {
    name: 'a document with open choices',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents/12/details');
      const button = page.getByRole('button', { name: 'Show choices Tags' });
      const hasFinger = await page.evaluate(() => matchMedia('(pointer: coarse)').matches);
      await (hasFinger ? button.tap() : button.click());
      await expect(page.getByRole('option', { name: 'Car' })).toBeVisible();
      // With a finger, React Aria waits for the keyboard of the phone before it shows the list.
      await expect(page.locator('[data-trigger=ComboBox]')).toHaveCSS('opacity', '1');
    },
  },
  {
    name: 'a document with all kinds of custom fields',
    prepare: async (page) => {
      const id = ownDocument(200);
      await page.request.patch(`api/documents/${id}/`, { data: { custom_fields: allValues } });
      await page.goto(`documents/${id}/details`);
      await expect(page.getByRole('textbox', { name: 'Contract number' })).toHaveValue('K-1');
      await expect(page.getByRole('row', { name: 'Pharmacy 2022' })).toBeVisible();
    },
  },
  {
    name: 'a document with entries that are not clear',
    prepare: async (page) => {
      const id = ownDocument(201);
      await page.request.patch(`api/documents/${id}/`, { data: { custom_fields: allValues } });
      await page.goto(`documents/${id}/details`);
      for (const [name, typed] of [
        ['Meter reading', 'many'],
        ['Amount', '1.234,567'],
        ['Valid until', '2026-02-31'],
      ] as const) {
        await page.getByRole('textbox', { name, exact: true }).fill(typed);
        await page.keyboard.press('Tab');
      }
      await page.getByRole('combobox', { name: 'Payment' }).fill('Never');
      await page.keyboard.press('Tab');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('alert').filter({ hasText: 'Payment' })).toBeVisible();
    },
  },
  {
    name: 'a document with the list of other custom fields',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await page.getByRole('button', { name: 'Add a field' }).click();
      await expect(page.getByRole('option', { name: 'Amount' })).toBeVisible();
    },
    again: async (page) => {
      await page.keyboard.press('Escape');
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await page.locator(':focus').scrollIntoViewIfNeeded();
      await page.keyboard.press('Enter');
      await expect(page.getByRole('dialog')).toBeVisible();
    },
  },
  {
    name: 'a document with a tag that came below a removed one',
    prepare: async (page) => {
      const id = ownDocument(242);
      await page.request.patch(`api/documents/${id}/`, { data: { tags: [8, 10] } });
      await page.goto(`documents/${id}/details`);
      await page
        .getByRole('row', { name: 'Flat', exact: true })
        .getByRole('button', { name: 'Remove' })
        .click();
      await page.request.patch(`api/documents/${id}/`, { data: { tags: [8, 10, 11] } });
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('button', { name: 'Keep all of them' })).toBeVisible();
    },
  },
  {
    name: 'a document after a save where the server has removed a tag',
    prepare: async (page) => {
      const id = ownDocument(243);
      await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
      await page.request.patch(`api/documents/${id}/`, { data: { tags: [1, 4] } });
      await page.goto(`documents/${id}/details`);
      await page.getByRole('textbox', { name: 'Title' }).fill(`Not new ${Math.random()}`);
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByText(/^Removed, because your settings/)).toBeVisible();
    },
  },
  {
    name: 'a save that stops, because one more tag lies below the inbox tag',
    prepare: async (page) => {
      await ownArchive(page);
      await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
      const putBelowInbox = (tag: number) => page.request.patch(`api/tags/${tag}/`, { data: { parent: 1 } });
      await putBelowInbox(5);
      await page.request.patch('api/documents/101/', { data: { tags: [1, 5, 8] } });
      await page.goto('documents/101/details');
      await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
      await expect(page.getByText(/This tag lies below/)).toBeVisible();
      await putBelowInbox(8);
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByText('that this page had not named before')).toBeVisible();
      await expect(page.getByText(/These tags lie below/)).toBeVisible();
    },
  },
  {
    name: 'a save that stops, because the names of the tags did not load',
    prepare: async (page) => {
      // The tests of this view share the document, so all of them send the same.
      const id = ownDocument(277);
      await page.request.patch(`api/documents/${id}/`, { data: { tags: [8, 10] } });
      let hasMore = false;
      await page.route(`**/api/documents/${id}/?*`, async (route) => {
        const answer = await route.fetch();
        const document = await answer.json();
        const tags = hasMore ? [...document.tags, 999_999] : document.tags;
        await route.fulfill({ response: answer, json: { ...document, tags } });
      });
      await page.goto(`documents/${id}/details`);
      const chip = page.getByRole('grid', { name: 'Tags' }).getByRole('row').filter({ hasText: 'Flat' });
      await expect(chip).toBeVisible();
      hasMore = true;
      await page.route('**/api/tags/*', (route) =>
        route.fulfill({ status: 400, json: { detail: 'Broken' } }),
      );
      await chip.getByRole('button', { name: 'Remove' }).click();
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByText(/the names of the tags did not load/)).toBeVisible();
    },
  },
  {
    name: 'the access of an own document that goes to somebody else',
    prepare: async (page) => {
      const id = ownDocument(244);
      await asUser(page, { is_superuser: false });
      await page.request.patch(`api/documents/${id}/`, { data: { owner: 1 } });
      await page.goto(`documents/${id}/details`);
      await page.getByRole('button', { name: 'Owner and access' }).click();
      await page.getByRole('combobox', { name: 'Owner' }).fill('bert');
      await page.keyboard.press('Enter');
      await expect(page.getByText(/you may lose your own access/)).toBeVisible();
    },
  },
  {
    name: 'the question about entries that are not saved, when a document goes to somebody else',
    prepare: async (page) => {
      const id = ownDocument(266);
      await asUser(page, { is_superuser: false });
      await page.request.patch(`api/documents/${id}/`, { data: { owner: 1 } });
      await page.goto(`documents/${id}/details`);
      await page.getByRole('textbox', { name: 'Title' }).fill('Typed before');
      await page.request.patch(`api/documents/${id}/`, { data: { title: `Changed ${Math.random()}` } });
      await page.getByRole('button', { name: 'Owner and access' }).click();
      await page.getByRole('combobox', { name: 'Owner' }).fill('bert');
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog', { name: /^Owner and access/ });
      await dialog.getByRole('button', { name: 'Save', exact: true }).click();
      await dialog.getByRole('button', { name: 'Save the entries first' }).click();
      await expect(dialog.getByText(/^The page cannot save all of them/)).toBeVisible();
    },
  },
  {
    name: 'an e-mail with a wrong address',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('documents/101/details');
      await page.getByRole('button', { name: 'Actions', exact: true }).click();
      await page.getByRole('menuitem', { name: 'Send by e-mail …' }).click();
      const dialog = page.getByRole('dialog', { name: /by e-mail$/ });
      await dialog.getByRole('textbox', { name: 'To', exact: true }).fill('bad');
      await dialog.getByRole('textbox', { name: 'Subject' }).fill('The contract');
      await dialog.getByRole('textbox', { name: 'Message' }).fill('Hello');
      await dialog.getByRole('button', { name: 'Send', exact: true }).click();
      await expect(dialog.getByText('is not a mail address')).toBeVisible();
    },
  },
  {
    name: 'the question before a document with entries goes to the trash',
    prepare: async (page) => {
      await page.goto(`documents/${ownDocument(267)}/details`);
      await page.getByRole('textbox', { name: 'Title' }).fill('Typed before');
      await page.getByRole('button', { name: 'Delete this document' }).click();
      await expect(page.getByText(/^The entries on this page/)).toBeVisible();
    },
  },
  {
    name: 'the trash with chosen documents, a version, and one that goes with the next clean-up',
    prepare: async (page) => {
      const first = await ownTrash(page, 31);
      await page.route('**/api/trash/?*', async (route) => {
        const answer = await (await route.fetch()).json();
        const version = answer.results.find(({ id }: { id: number }) => id === first + 25);
        if (version) Object.assign(version, { root_document: 12, original_file_name: 'signed.pdf' });
        await route.fulfill({ json: answer });
      });
      await page.goto('trash?page=2');
      await expect(page.getByText('Goes with the next clean-up')).toBeVisible();
      await page.getByRole('row', { name: /Old letter 27\b/ }).click();
      await expect(page.getByText(/^\W*1\W* of \W*31\W* selected$/)).toBeVisible();
    },
  },
  {
    name: 'a long deletion in the trash',
    prepare: async (page) => {
      await ownTrash(page, 450);
      let requests = 0;
      await page.route('**/api/trash/', async (route) => {
        requests += 1;
        if (requests === 1) await route.continue();
      });
      await page.goto('trash');
      await page.getByRole('button', { name: 'Empty the trash' }).click();
      await page.getByRole('alertdialog').getByRole('button', { name: 'Delete for good' }).click();
      await expect(page.getByRole('progressbar')).toContainText(/200\W* of \W*450\W* deleted for good/);
    },
  },
  {
    name: 'a restore that continues on the server',
    prepare: async (page) => {
      await ownTrash(page, 450);
      await page.route('**/api/trash/restore/*/', (route) =>
        route.fulfill({ json: { status: 'pending', result: {} } }),
      );
      await page.goto('trash');
      await page.getByRole('button', { name: 'Restore all' }).click();
      await page.getByRole('alertdialog').getByRole('button', { name: 'Restore' }).click();
      await expect(page.getByRole('alertdialog')).toContainText(
        'The restore continues if you close this tab.',
      );
    },
  },
  {
    name: 'the trash without the right to delete',
    prepare: async (page) => {
      await ownTrash(page, 3);
      await page.route('**/api/trash/?*', async (route) => {
        const answer = await (await route.fetch()).json();
        for (const entry of answer.results) entry.user_access.delete = false;
        await route.fulfill({ json: answer });
      });
      await page.goto('trash');
      await expect(page.getByText(/^You do not have the right to restore or delete/)).toBeVisible();
    },
  },
  {
    name: 'the tasks with an open entry and a selected one',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('tasks');
      const entry = (name: string) => page.locator('[data-task]').filter({ hasText: name });
      await entry('Rent.pdf').getByRole('checkbox').press('Space');
      await entry('Contract of the house.docx')
        .getByRole('button', { name: /^Details/ })
        .press('Enter');
      await expect(page.getByRole('region', { name: 'Result', exact: true })).toBeVisible();
    },
  },
  {
    name: 'a dismissed task, found by its number',
    prepare: async (page) => {
      await page.goto(`tasks?task_id=${dismissedTask}`);
      await expect(page.getByText('Dismissed', { exact: true })).toBeVisible();
    },
  },
  {
    name: 'the tasks without a match, and with choices that find nothing',
    prepare: async (page) => {
      await page.goto('tasks?text=nothing+like+this');
      await expect(page.getByText('No task matches these filters.')).toBeVisible();
      if (isNarrow(page)) await page.getByRole('button', { name: /^Filters/ }).click();
      await page.getByRole('button', { name: /Type$/ }).click();
      await expect(page.getByRole('option', { name: 'Fetching mail' })).toBeVisible();
    },
    accepted: behindOpenChoices,
  },
  {
    name: 'the log files, after the user has scrolled up',
    prepare: async (page) => {
      await page.goto('logs');
      const lines = page.getByRole('region', { name: /^Lines of/ });
      await expect(lines.getByText('waiting for work')).toBeInViewport();
      await lines.evaluate((element) => element.scrollBy({ top: -60 }));
      await expect(page.getByRole('button', { name: 'Go to the newest line' })).toBeVisible();
    },
  },
  {
    name: 'a log without a file',
    prepare: async (page) => {
      await page.goto('logs?log=celery');
      await expect(page.getByText('This log has no lines yet.')).toBeVisible();
    },
  },
  {
    name: 'the empty trash, and a server that does not empty it by itself',
    prepare: async (page) => {
      await ownTrash(page, 0, { ofServer: { trash_cleanup_enabled: false } });
      await page.goto('trash');
      await expect(page.getByText('The trash is empty.')).toBeVisible();
    },
  },
  {
    name: 'a document with a part that did not load',
    prepare: async (page) => {
      const id = ownDocument(256);
      const custom_fields = [{ field: 9, value: [id] }];
      await page.request.patch(`api/documents/${id}/`, { data: { custom_fields } });
      // The answer for the files of an older version, after an update.
      await page.route('**/document-links-field*.js', (route) => route.fulfill({ status: 404 }));
      await page.goto(`documents/${id}/details`);
      await expect(page.getByText(/^This part of the page did not load/)).toBeVisible();
    },
  },
  {
    name: 'a document after a save without an answer',
    prepare: async (page) => {
      const id = ownDocument(257);
      await page.route(requestsOf(id), (route) =>
        // A proxy says this when the server takes too long.
        route.request().method() === 'PATCH' ? route.fulfill({ status: 504 }) : route.fallback(),
      );
      await page.goto(`documents/${id}/details`);
      await page.getByRole('textbox', { name: 'Title' }).fill('On its way');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByText(/nobody knows yet/)).toBeVisible();
    },
  },
  {
    name: 'a document with an entry in a deleted custom field, and with an amount that is not clear',
    prepare: async (page) => {
      const id = ownDocument(258);
      const name = `Zz deleted ${Math.random()}`;
      const created = await page.request.post('api/custom_fields/', { data: { name, data_type: 'string' } });
      const { id: field } = await created.json();
      const custom_fields = [
        { field: 8, value: '1,234.567 EUR' },
        { field, value: 'K-1' },
      ];
      await page.request.patch(`api/documents/${id}/`, { data: { custom_fields } });
      await page.goto(`documents/${id}/details`);
      await page.getByRole('textbox', { name }).fill('K-2');
      await page.request.delete(`api/custom_fields/${field}/`);
      await comeBack(page);
      await expect(page.getByText(/You can still copy your entry/)).toBeVisible();
    },
  },
  {
    name: 'the custom fields in the list',
    prepare: async (page) => {
      await showCustom(page, 'table');
      await page.goto(`documents?id__in=${withFields.join()}`);
      await expect(page.getByRole('columnheader', { name: 'Belongs to' })).toBeVisible();
      await expect(page.getByRole('row').filter({ hasText: '€' }).first()).toBeVisible();
    },
  },
  {
    name: 'the custom fields on small cards',
    prepare: async (page) => {
      await showCustom(page, 'smallCards');
      await page.goto(`documents?id__in=${withFields.join()}`);
      await expect(page.locator('[data-document]').filter({ hasText: 'Belongs to' }).first()).toBeVisible();
    },
  },
  {
    name: 'a document with an open calendar',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.goto('documents/12/details');
      await page.getByRole('button', { name: /Show calendar/ }).click();
      await expect(page.getByRole('grid', { name: 'December 2020' })).toBeVisible();
    },
  },
  {
    name: 'a list of 25 tags with a tree, all of them chosen',
    prepare: async (page) => {
      await ownArchive(page);
      for (let index = 1; index <= 12; index += 1) {
        const tag = {
          name: `A tag with quite a long name ${index}`,
          matching_algorithm: 1,
          match: 'rent lease',
        };
        await page.request.post('api/tags/', { data: { ...tag, parent: index > 9 ? 11 : null } });
      }
      await page.request.post('api/tags/', { data: { name: 'Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww' } });
      await page.goto('attributes/tags');
      await page.getByRole('button', { name: /^Select all/ }).click();
      await expect(page.getByText(/25\W* of \W*25\W* selected/)).toBeVisible();
    },
  },
  {
    name: 'correspondents of somebody else, and one of them is chosen',
    prepare: async (page) => {
      await ownArchive(page);
      const label = { name: 'Not my office', owner: 2 };
      const { id } = await (await page.request.post('api/correspondents/', { data: label })).json();
      const set_permissions = { view: { users: [3] } };
      await page.request.patch(`api/correspondents/${id}/`, { data: { set_permissions } });
      const rights = ['uisettings', 'document', 'correspondent'].map((kind) => `view_${kind}`);
      await asUser(page, { id: 3, permissions: [...rights, 'change_correspondent', 'delete_correspondent'] });
      await page.goto('attributes/correspondents?name=office');
      await page
        .getByRole('row', { name: /Not my office/ })
        .locator('label')
        .click();
      await expect(page.getByText(/of the selected entries belongs to somebody else/)).toBeVisible();
    },
  },
  {
    name: 'the question before a deletion, after another tag came below',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('attributes/tags');
      await page.getByRole('row', { name: /^Car/ }).locator('label').click();
      await page.request.post('api/tags/', { data: { name: 'Garage', parent: 5 } });
      await page.getByRole('button', { name: 'Delete', exact: true }).click();
      const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
      await question.getByRole('button', { name: 'Delete' }).click();
      await expect(question.getByText(/^Nothing is deleted yet/)).toBeVisible();
    },
  },
  {
    name: 'a list of document types without a match',
    prepare: async (page) => {
      await page.goto('attributes/documenttypes?name=nobody+has+this');
      await expect(page.getByText(/^No name contains/)).toBeVisible();
    },
  },
  {
    name: 'the actions of a tag on a phone',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.setViewportSize({ width: 390, height: 900 });
      await page.goto('attributes/tags');
      await page.getByRole('button', { name: /^Actions for \W*Car/ }).click();
      await expect(page.getByRole('menuitem', { name: 'Edit' })).toBeVisible();
    },
  },
  {
    name: 'the dialog for a tag with its access and with a refused pattern',
    prepare: async (page) => {
      await ownArchive(page);
      await page.request.patch('api/tags/5/', { data: { matching_algorithm: 4, match: 'rent' } });
      await page.goto('attributes/tags');
      await page.getByRole('button', { name: 'Car', exact: true }).click();
      const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
      await dialog.getByRole('textbox', { name: 'Pattern' }).fill('(');
      await dialog.getByText('Owner and access').click();
      await expect(dialog.getByRole('group', { name: 'Who may see it' })).toBeVisible();
      await dialog.getByRole('button', { name: 'Save' }).click();
      await expect(dialog.getByText(/not a regular expression/)).toBeVisible();
    },
  },
  {
    name: 'the dialog for a storage path with a mistake, after it was tried',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('attributes/storagepaths');
      await page.getByRole('button', { name: 'House', exact: true }).click();
      const dialog = page.getByRole('dialog', { name: 'Edit the storage path' });
      await dialog.getByRole('combobox', { name: 'Try it with a document' }).fill('note 7');
      await page.getByRole('option', { name: 'Delivery note 7' }).click();
      await expect(dialog.getByRole('status').first()).toHaveText(/^house\/.*\.pdf$/);
      await dialog.getByRole('textbox', { name: 'Template' }).fill('{{ bad');
      await expect(dialog.getByRole('status').first()).toHaveText(/^This template has a mistake/);
      await dialog.getByRole('button', { name: 'Save' }).click();
      await expect(dialog.getByText('This template has a mistake.')).toBeVisible();
    },
  },
  {
    name: 'the dialog for a tag that somebody else has changed',
    prepare: async (page) => {
      await ownArchive(page);
      await page.goto('attributes/tags');
      await page.getByRole('button', { name: 'Car', exact: true }).click();
      const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
      await dialog.getByRole('textbox', { name: 'Name' }).fill('Vehicle');
      await page.request.patch('api/tags/5/', { data: { name: 'Automobile' } });
      await dialog.getByRole('button', { name: 'Save' }).click();
      await expect(dialog.getByRole('button', { name: 'Keep my entry' })).toBeVisible();
    },
  },
];

const color = (page: Page) => page.getByRole('textbox', { name: 'Color of buttons and links', exact: true });

const configurationViews: View[] = [
  {
    name: 'the configuration with wrong JSON',
    prepare: async (page) => {
      await page.goto('config/ocr');
      const options = page.getByRole('textbox', { name: 'Options as JSON' });
      await options.fill('{bad');
      await expect(options).toHaveAttribute('aria-invalid', 'true');
    },
  },
  {
    name: 'the configuration after a refused save',
    prepare: async (page) => {
      await page.route('**/api/config/1/', (route) =>
        route.request().method() === 'PATCH'
          ? route.fulfill({ status: 400, json: { language: ['There is no such language.'] } })
          : route.fallback(),
      );
      await page.goto('config/ocr');
      await page.getByRole('textbox', { name: 'Languages' }).fill('xyz');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('alert')).toBeVisible();
    },
  },
];

const settingsViews: View[] = [
  {
    name: 'the settings with a color that is none',
    prepare: async (page) => {
      await asUser(page, { settings: { dark_mode: { use_system: false } } });
      await page.goto('settings');
      await color(page).fill('purple');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('alert')).toBeVisible();
      await expect(color(page)).toBeFocused();
    },
  },
  {
    name: 'the settings after a refused save',
    prepare: async (page) => {
      await page.route('**/api/ui_settings/', (route) =>
        route.request().method() === 'POST' ? route.fulfill({ status: 400, json: {} }) : route.fallback(),
      );
      await page.goto('settings/notifications');
      await page.getByRole('checkbox', { name: 'Tell me when a file is in the archive' }).press('Space');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('alert')).toBeVisible();
    },
  },
  {
    name: 'the settings after the language has changed',
    prepare: async (page) => {
      await asUser(page, { settings: {} });
      await page.goto('settings');
      await page.getByRole('button', { name: /Language$/ }).click();
      await page.getByRole('option', { name: /^English \(UK\)|^British English/ }).click();
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('button', { name: 'Load again' })).toBeVisible();
    },
  },
  {
    name: 'the settings of a user who may not save them',
    prepare: async (page) => {
      const settings = { theme: { color: '#7722aa' } };
      await asUser(page, { permissions: ['view_uisettings', 'view_mailaccount'], settings });
      await page.goto('settings/general');
      await expect(page.getByText(/You can see your settings/)).toBeVisible();
    },
  },
  {
    name: 'the settings with a language model, and with another owner of new objects',
    prepare: async (page) => {
      const permissions = { default_owner: 2, default_view_users: [3], default_edit_groups: [1] };
      await asUser(page, { settings: { ai_enabled: true, permissions } });
      await page.goto('settings/documents');
      await expect(page.getByRole('button', { name: /Source of the suggestions$/ })).toBeVisible();
      await page.getByRole('link', { name: 'Permissions', exact: true }).click();
      await expect(page.getByRole('row', { name: 'Accounting' })).toBeVisible();
    },
  },
];

/** Documents without tags and an owner. */
const plainDocuments = 'documents?id__in=101,102,103';

/** Selects the documents of a page, and finds the button for a menu of their actions. */
const actionsOfSelection = async (page: Page, address = plainDocuments): Promise<void> => {
  await page.goto(address);
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page
    .locator('[data-document]')
    .first()
    .click({ position: { x: 3, y: 12 } });
  await expect(page.getByRole('region', { name: 'Change the selected documents' })).toBeVisible();
};
/** The page then shows an address for copying by hand. */
const withoutClipboard = (page: Page) =>
  page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { value: undefined });
    Object.defineProperty(Document.prototype, 'execCommand', { value: () => false });
  });
/** A link to a ZIP file that the server cannot pack, see dev/shares.ts. */
async function brokenBundle(page: Page): Promise<void> {
  await page.request.patch('api/documents/101/', { data: { title: 'Without a file' } });
  await page.request.post('api/share_link_bundles/', { data: { document_ids: [101, 102] } });
}
const openAction = async (page: Page, name: string): Promise<void> => {
  const bar = page.getByRole('region', { name: 'Change the selected documents' });
  const all = bar.getByRole('button', { name: 'Change', exact: true });
  const more = bar.getByRole('button', { name: 'Actions', exact: true });
  const one = bar.getByRole('button', { name, exact: true });
  await expect(all.or(more)).toBeVisible();
  if (await one.isVisible()) return one.click();
  // A narrow window has one button with a menu.
  await all.or(more).click();
  await page.getByRole('menuitem', { name }).click();
};
const chooseEntry = async (page: Page, menu: string, ...entries: string[]): Promise<void> => {
  await openAction(page, menu);
  for (const entry of entries) await page.getByRole('option', { name: entry }).click();
};
const applyChoice = (page: Page) => page.getByRole('button', { name: 'Apply' }).click();

const bulkViews: View[] = [
  {
    name: 'the open menu for the tags of selected documents',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await ownArchive(page);
      await page.request.patch('api/documents/101/', { data: { tags: [5] } });
      await page.goto(plainDocuments);
      await expect(page.locator('[data-document]')).toHaveCount(3);
      for (const id of [101, 102]) {
        await page.locator(`[data-document="${id}"]`).click({ position: { x: 3, y: 12 } });
      }
      await chooseEntry(page, 'Tags', 'Appliances');
      await expect(page.getByRole('option', { name: 'Car' })).toContainText('only some');
      await expect(page.getByRole('option', { name: 'Kitchen' })).toContainText('add');
    },
  },
  {
    name: 'the question for many documents with all names of many tags',
    prepare: async (page) => {
      await ownArchive(page);
      for (let index = 1; index <= 30; index += 1)
        await page.request.post('api/tags/', { data: { name: `Wheel ${index}`, parent: 5 } });
      for (const id of [101, 102, 103])
        await page.request.patch(`api/documents/${id}/`, { data: { tags: [5] } });
      await actionsOfSelection(page);
      await chooseEntry(page, 'Tags', 'Car');
      await applyChoice(page);
      const question = page.getByRole('alertdialog');
      await question.getByText('All names').click();
      await expect(question.getByText(/Wheel 30/)).toBeVisible();
    },
  },
  {
    name: 'the actions for selected documents in a narrow window',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.setViewportSize({ width: 390, height: 900 });
      await actionsOfSelection(page);
      await page
        .getByRole('region', { name: 'Change the selected documents' })
        .getByRole('button', { name: 'Change', exact: true })
        .click();
      await expect(page.getByRole('menuitem', { name: 'Tags' })).toBeVisible();
    },
  },
  {
    name: 'a menu for selected documents whose state did not load',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await page.route('**/api/documents/selection_data/', (route) =>
        route.fulfill({ status: 503, body: 'Too many requests' }),
      );
      await actionsOfSelection(page);
      await openAction(page, 'Tags');
      await expect(page.getByText('Your choice stays.')).toBeVisible();
    },
  },
  {
    name: 'the access of many documents that others lose, without the lists of users and groups',
    prepare: async (page) => {
      await ownArchive(page);
      await asUser(page, { permissions: ['view_document', 'change_document'] });
      await page.goto(plainDocuments);
      await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
      await openAction(page, 'Owner and access');
      await page.getByRole('checkbox', { name: /^Keep the present access/ }).press('Space');
      await expect(page.getByText(/now lose it/)).toBeVisible();
    },
  },
  {
    name: 'the question before a share link goes away, beside a new link without an end',
    prepare: async (page) => {
      await ownArchive(page);
      await withoutClipboard(page);
      await page.goto('documents/101/details');
      await page.getByRole('button', { name: 'Share links' }).click();
      await page.getByRole('button', { name: /The link ends$/ }).click();
      await page.getByRole('option', { name: 'Never' }).click();
      await page.getByRole('button', { name: 'Create and copy' }).click();
      await expect(page.getByRole('textbox', { name: 'Address of the link' })).toBeVisible();
      await page.getByRole('button', { name: /^Delete the link: / }).click();
      await expect(page.getByText('The address stops working at once')).toBeVisible();
    },
  },
  {
    name: 'share links that work, that have ended, and that never do',
    prepare: async (page) => {
      await ownArchive(page);
      const url = new URL('/', test.info().project.use.baseURL).href;
      await page.context().addCookies([{ name: 'test_rights', url, value: '2.add_sharelink' }]);
      await page.request.post('api/share_links/', { data: { document: 101 } });
      await page.context().clearCookies({ name: 'test_rights' });
      await page.request.post('api/share_links/', { data: { document: 102 } });
      const expiration = '2026-01-31T12:00:00Z';
      await page.request.post('api/share_links/', { data: { document: 103, expiration } });
      await page.goto('share-links');
      await expect(page.getByText('Never ends')).toHaveCount(2);
      await expect(page.getByText(/^Ended/)).toBeVisible();
    },
  },
  {
    name: 'share links to ZIP files, with one that failed',
    prepare: async (page) => {
      await ownArchive(page);
      await brokenBundle(page);
      await page.request.post('api/share_link_bundles/', { data: { document_ids: [102, 103] } });
      await page.goto('share-links?type=bundles');
      await expect(page.getByText(/does not find the file of one/)).toBeVisible({ timeout: 15_000 });
      await expect(page.getByText('Ready')).toBeVisible();
    },
  },
  {
    name: 'a link to several documents whose file the server could not pack',
    prepare: async (page) => {
      await ownArchive(page);
      await page.request.patch('api/documents/101/', { data: { title: 'Without a file' } });
      await page.goto(plainDocuments);
      await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
      await openAction(page, 'Share as one link');
      await page.getByRole('button', { name: 'Create and copy' }).click();
      await expect(page.getByText(/does not find the file of one/)).toBeVisible({ timeout: 10_000 });
    },
  },
  {
    name: 'the actions for documents of somebody else',
    prepare: async (page) => {
      await ownArchive(page);
      const set_permissions = { view: { users: [1], groups: [] }, change: { users: [], groups: [] } };
      await page.request.patch('api/documents/102/', { data: { owner: 2, set_permissions } });
      await asUser(page, { permissions: ['view_document', 'change_document', 'view_tag', 'view_user'] });
      await page.goto(plainDocuments);
      await page.locator('[data-document="102"]').click({ position: { x: 3, y: 12 } });
      await expect(page.getByRole('region', { name: 'Change the selected documents' })).toBeVisible();
    },
  },
  {
    name: 'the values of custom fields for many documents, with an entry that is none',
    prepare: async (page) => {
      await actionsOfSelection(page);
      await chooseEntry(page, 'Custom fields', 'Amount', 'Valid until', 'Checked', 'Payment');
      await applyChoice(page);
      const dialog = page.getByRole('dialog', { name: /^Change/ });
      await dialog.getByRole('textbox', { name: 'Valid until' }).fill('soon');
      await dialog.getByRole('button', { name: 'Change' }).click();
      await expect(dialog.getByText('Nothing was sent')).toBeVisible();
    },
  },
  {
    name: 'the question before a change, after one more document has come',
    prepare: async (page) => {
      await ownArchive(page);
      // Its message can be faster than the click below, and then the question has the new number already.
      await withoutLiveConnection(page);
      await page.request.patch('api/documents/101/', { data: { tags: [4] } });
      await page.goto('documents?tags__id__all=4&title_search=delivery');
      await expect(page.locator('[data-document]')).toHaveCount(1);
      await page.getByRole('button', { name: 'Select', exact: true }).click();
      await page.getByRole('menuitem', { name: /^The whole list/ }).click();
      await chooseEntry(page, 'Tags', 'Car');
      await applyChoice(page);
      const question = page.getByRole('alertdialog', { name: /^Change/ });
      await expect(question).toBeVisible();
      await page.request.patch('api/documents/102/', { data: { tags: [4] } });
      await question.getByRole('button', { name: 'Change' }).click();
      await expect(question.getByText(/^Nothing has changed yet/)).toBeVisible();
    },
  },
  {
    name: 'the notice about a change that still runs',
    prepare: async (page) => {
      await ownArchive(page);
      // The server never says that it is done.
      await page.routeWebSocket(liveAddress, (socket) => {
        const server = socket.connectToServer();
        server.onMessage((message) => {
          if (!String(message).includes('bulk_operation_status')) socket.send(message);
        });
      });
      await actionsOfSelection(page);
      await chooseEntry(page, 'Tags', 'Car');
      await applyChoice(page);
      await page
        .getByRole('alertdialog', { name: /^Change/ })
        .getByRole('button', { name: 'Change' })
        .click();
      await expect(page.getByText(/still has to change/)).toBeVisible();
    },
  },
];

const rule = (rule_type: number, value: string) => ({ rule_type, value });

/** Opens a view of an own archive, whose rules have everything that the page has to explain. */
async function openView(page: Page): Promise<void> {
  await ownArchive(page);
  const filter_rules = [
    rule(6, '4'),
    rule(17, '999'),
    rule(26, '998'),
    rule(21, 'invalid'),
    rule(42, '["x"]'),
  ];
  const data = { name: 'Papers with a long name for the insurance', icon: 'receipt', filter_rules };
  const { id } = await (await page.request.post('api/saved_views/', { data })).json();
  const saved_views = { sidebar_views_visible_ids: [id], dashboard_views_visible_ids: [id] };
  await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
  await page.goto(`view/${id}`);
  await expect(page.getByText(/cannot use \W*2\W* rules/)).toBeVisible();
  await expect(page.getByText('names a correspondent that was deleted')).toBeVisible();
}

const savedViews: View[] = [
  {
    name: 'the dashboard with a table, cards, an empty view and one that fails',
    prepare: async (page) => {
      await ownArchive(page);
      const ids: number[] = [];
      for (const data of [
        { name: 'Papers with a long name for the insurance', page_size: 3 },
        { name: 'Cards', page_size: 2, display_mode: 'smallCards' },
        { name: 'Letters', page_size: 1, display_mode: 'largeCards' },
        { name: 'Nothing', filter_rules: [rule(0, 'no such title')] },
        { name: 'Broken', filter_rules: [rule(0, 'broken'), rule(42, '["x"]')] },
      ])
        ids.push((await (await page.request.post('api/saved_views/', { data })).json()).id);
      const saved_views = { dashboard_views_visible_ids: ids, dashboard_views_sort_order: ids };
      await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
      await page.route(/=broken&/, (route) => route.fulfill({ status: 503, json: {} }));
      await page.goto('dashboard');
      await expect(page.locator('[data-document]')).toHaveCount(6);
      await expect(page.getByText('The documents of this view could not be loaded.')).toBeVisible();
      await expect(page.getByText('This view has no documents at the moment.')).toBeVisible();
    },
  },
  {
    name: 'a changed view with everything that it has to explain',
    prepare: async (page) => {
      await openView(page);
      await page.goto(`${page.url()}?changed=1&tags__id__all=4,999&title__istartswith=Tax`);
      await expect(page.getByText('A view cannot keep this filter.')).toBeVisible();
    },
  },
  {
    name: 'the open menu of the saved views',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await openView(page);
      await page.getByRole('radio', { name: 'Table' }).click();
      await page.getByRole('button', { name: 'Saved views, this one is changed' }).click();
      await expect(page.getByRole('menuitem', { name: 'Papers of the house' })).toBeVisible();
    },
  },
  {
    name: 'all saved views with changes, one of somebody else and an order',
    prepare: async (page) => {
      await openView(page);
      const { id } = await (await page.request.post('api/saved_views/', { data: { name: 'Bills' } })).json();
      const saved_views = { sidebar_views_visible_ids: [1, id], dashboard_views_visible_ids: [] };
      await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
      await page.goto('savedviews');
      const bills = page.getByRole('region', { name: 'Bills', exact: true });
      await bills.getByRole('textbox', { name: 'Name' }).fill('My bills');
      await page.request.patch(`api/saved_views/${id}/`, { data: { name: 'Our bills' } });
      await bills.getByRole('option', { name: 'Pages' }).press('Enter');
      await bills.getByText(/^Picture: /).click();
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByText(/^Not saved: /)).toBeVisible();
    },
  },
  {
    name: 'the dashboard with a saved view',
    prepare: async (page) => {
      await openView(page);
      await page.goto('dashboard');
      await expect(page.getByRole('main').getByRole('link', { name: /^Papers with/ })).toBeVisible();
    },
  },
  {
    name: 'the open pictures and the access of a new view',
    prepare: async (page) => {
      await openView(page);
      await page.getByRole('button', { name: 'Saved views', exact: true }).click();
      await page.getByRole('menuitem', { name: /^Save as/ }).click();
      const dialog = page.getByRole('dialog', { name: 'Save the list as a view' });
      await dialog.getByText('Owner and access').click();
      await dialog.getByText(/^Picture: /).click();
      await expect(dialog.getByRole('option', { name: 'Receipt' })).toBeVisible();
      await expect(dialog.getByRole('group', { name: 'Who may see it' })).toBeVisible();
    },
  },
  {
    name: 'the question before the user leaves a changed view',
    prepare: async (page) => {
      await openView(page);
      await page.getByRole('radio', { name: 'Table' }).click();
      await page.getByRole('link', { name: /, to the dashboard$/ }).click();
      await expect(page.getByRole('button', { name: 'Save and leave' })).toBeVisible();
    },
  },
];

/** States of the pages that need more than an address. */
async function openWorkflowSearch(page: Page) {
  const workflow = { id: 1, name: 'Assign the filing team' };
  await page.route(/\/api\/search\/\?/, (route) =>
    route.fulfill({
      json: {
        total: 1,
        documents: [],
        saved_views: [],
        tags: [],
        correspondents: [],
        document_types: [],
        storage_paths: [],
        users: [],
        groups: [],
        custom_fields: [],
        mail_accounts: [],
        mail_rules: [],
        workflows: [workflow],
      },
    }),
  );
  await page.route('**/api/workflows/1/', (route) => route.fulfill({ json: workflow }));
  await openPage(page, 'dashboard');
  const field = page.getByRole('searchbox', { name: 'Search the archive' });
  await field.fill('Filing');
  const result = page.getByRole('link', { name: /Edit.*Assign the filing team/ });
  await expect(result).toBeVisible();
  return result;
}

export const views: View[] = [
  {
    name: 'a step of the archive tour',
    prepare: async (page) => {
      await asUser(page, {});
      await page.goto('settings');
      await page.getByRole('button', { name: 'Take a tour' }).click();
      await expect(page.getByRole('dialog', { name: 'Archive tour' })).toBeVisible();
      await expect(page.locator('[data-tour-marker]')).toBeVisible();
    },
  },
  ...documentViews,
  ...bulkViews,
  ...savedViews,
  ...settingsViews,
  ...configurationViews,
  ...parts,
  {
    name: 'the results of the archive search',
    prepare: async (page) => {
      await openWorkflowSearch(page);
    },
  },
];

/** Files with a dialog of React Aria itself, for example in a popover, and the view that opens it. */
export const popovers: Record<string, string> = {
  'documents/add-field-menu.tsx': 'a document with the list of other custom fields',
  'documents/filters/entry-popover.tsx': 'the open filter by tags',
  'documents/filters/menu-frame.tsx': 'the open menu for the owner',
  'documents/list/parts.tsx': 'the dates of a card',
  'frame/bell.tsx': 'the list of notifications',
  'frame/frame.tsx': 'the navigation with icons only, and the one of a phone',
  'frame/tour.tsx': 'a step of the archive tour',
  'parts/date-field.tsx': 'a document with an open calendar',
  // It is the dialog that all others use.
  'parts/dialog.tsx': 'the common parts',
};

export interface DialogView {
  /** Goes to the page and finds the control that opens the dialog. The focus has to come back to it. */
  opener: (page: Page) => Promise<Locator>;
  open: (page: Page, opener: Locator) => Promise<void>;
  /** As in `View`. */
  accepted?: string[];
  /** The control with the focus after the dialog, if it is not the opener. */
  back?: (page: Page) => Locator;
}

const press = (_: Page, opener: Locator) => opener.press('Enter');
const userMenu = async (page: Page) => {
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  return page.getByRole('button', { name: /your account/ });
};
const fromMenu = (entry: string) => async (page: Page, opener: Locator) => {
  await opener.press('Enter');
  await page.getByRole('menuitem', { name: entry }).press('Enter');
};
const document = async (page: Page) => {
  await page.goto(`documents/${ownDocument(29)}/details`);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
};
const newLabel = (name: string): DialogView => ({
  opener: async (page) => {
    await document(page);
    return page.getByRole('button', { name, exact: true });
  },
  open: press,
});

/** A press on the name opens it. The button beside it is in a menu on a phone. */
const editLabel = (list: string, name: string): DialogView => ({
  opener: async (page) => {
    await page.goto(`attributes/${list}`);
    return page.getByRole('button', { name, exact: true });
  },
  // The arrows lead the keyboard to a button of a row, see e2e/labels.spec.ts.
  open: (_, opener) => opener.click(),
});

/** A dialog for a mail rule, from its button or from the menu of a phone. */
const fromMailRule = (entry: string, isReady: (page: Page) => Promise<void>): DialogView => ({
  opener: async (page) => {
    await page.goto('mail');
    const own = page.getByRole('button', { name: new RegExp(`^${entry} of \\W*Invoices of the bank`) });
    return own.or(page.getByRole('button', { name: /^Actions for \W*Invoices of the bank/ }));
  },
  open: async (page, opener) => {
    const isMenu = (await opener.getAttribute('aria-haspopup')) !== null;
    await (isMenu ? fromMenu(entry)(page, opener) : opener.press('Enter'));
    await isReady(page);
  },
});

/** A dialog for selected documents, from the menu with the actions or from the one of a narrow window. */
const fromActions = (
  documents: number,
  entry: string,
  isReady: (page: Page) => Promise<void>,
  prepare?: (page: Page) => Promise<void>,
): DialogView => ({
  opener: async (page) => {
    await ownArchive(page);
    await prepare?.(page);
    await page.goto(plainDocuments);
    for (const id of [101, 102, 103].slice(0, documents))
      await page.locator(`[data-document="${id}"]`).click({ position: { x: 3, y: 12 } });
    const bar = page.getByRole('region', { name: 'Change the selected documents' });
    const button = bar.getByRole('button', { name: /^(Change|Actions)$/ });
    await expect(button).toBeVisible();
    return button;
  },
  open: async (page, opener) => {
    await fromMenu(entry)(page, opener);
    await isReady(page);
  },
});

/** A second file on a private copy lets these dialogs open on a desktop or a phone. */
async function fileMenu(page: Page) {
  await ownArchive(page);
  const document = { name: 'revised.pdf', mimeType: 'application/pdf', buffer: Buffer.from('new') };
  const upload = await page.request.post('api/documents/101/update_version/', { multipart: { document } });
  expect(upload.ok()).toBe(true);
  await page.goto('documents/101/content');
  return page.getByRole('button', { name: /^File versions/ });
}

const editPdf = async (page: Page) => {
  await ownArchive(page);
  const body = Buffer.from(createPdf('The receipt', 'Depaper', 3));
  await page.route('**/download/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
  await page.goto('documents/101/details');
  return page.getByRole('button', { name: 'Edit PDF pages', exact: true });
};

const openEditor = async (page: Page, opener: Locator) => {
  await press(page, opener);
  await expect(page.getByRole('img', { name: /^Page \W*1\W*$/ })).toBeVisible();
};

/** Each dialog of the interface, under the name of its title in the catalog. */
export const dialogs: Record<string, DialogView> = {
  'chat-title': {
    opener: async (page) => {
      await asUser(page, { ofServer: { ai_enabled: true, ai_chat_enabled: true } });
      await page.goto('dashboard');
      return page.getByRole('button', { name: 'Ask about documents' });
    },
    open: press,
  },
  'pdf-edit': { opener: editPdf, open: openEditor },
  'pdf-review': {
    opener: editPdf,
    open: async (page, opener) => {
      await openEditor(page, opener);
      const dialog = page.getByRole('dialog');
      await dialog.getByRole('button', { name: 'Next', exact: true }).press('Enter');
      await expect(dialog.getByRole('button', { name: 'Confirm' })).toBeVisible();
    },
  },
  'pdf-discard': {
    opener: async (page) => {
      await openEditor(page, await editPdf(page));
      const dialog = page.getByRole('dialog');
      await dialog.getByRole('button', { name: /^Turn page \W*1\W* left/ }).press('Enter');
      return dialog.getByRole('button', { name: 'Cancel' });
    },
    open: async (page, opener) => {
      await press(page, opener);
      await expect(page.getByRole('alertdialog')).toBeVisible();
    },
  },
  'pdf-unlock': {
    opener: async (page) => {
      await ownArchive(page);
      const phrase = randomBytes(8).toString('hex');
      const body = Buffer.from(createPdf('The receipt', 'Depaper', 2, { phrase }));
      await page.route('**/preview/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
      await page.goto('documents/101/preview');
      const password = page.getByLabel('Password of the file');
      await password.fill(phrase);
      await password.press('Enter');
      return page.getByRole('button', { name: 'Remove PDF password', exact: true });
    },
    open: press,
  },
  'file-upload': { opener: fileMenu, open: fromMenu('Upload a version') },
  'combine-attach': { opener: fileMenu, open: fromMenu('Add another document') },
  'combine-versions': fromActions(3, 'Combine as versions', (page) =>
    expect(page.getByRole('dialog').getByRole('row')).toHaveCount(2),
  ),
  'file-rename': { opener: fileMenu, open: fromMenu('Rename version') },
  'file-delete': { opener: fileMenu, open: fromMenu('Delete version') },
  'file-discard-question': {
    opener: fileMenu,
    open: async (page, opener) => {
      await page.getByRole('textbox', { name: 'Content' }).fill('Another word');
      await opener.press('Enter');
      await page.getByRole('menuitemradio', { name: /Original/ }).press('Enter');
    },
  },
  account: { opener: userMenu, open: fromMenu('Your account') },
  'language-and-dates': { opener: userMenu, open: fromMenu('Language and dates') },
  keyboard: { opener: userMenu, open: fromMenu('Keyboard') },
  'global-search-rename': {
    opener: openWorkflowSearch,
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('dialog').getByRole('textbox', { name: 'Name' })).toHaveValue(
        'Assign the filing team',
      );
    },
  },
  'server-state': {
    opener: async (page) => {
      await openPage(page, 'settings');
      return page.getByRole('button', { name: /^State of the server/ });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('dialog').getByRole('heading', { name: 'Health' })).toBeVisible();
    },
  },
  'release-about': {
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('dialog', { name: 'About Depaper' })).toBeVisible();
      await expect(page.getByRole('dialog', { name: 'Main navigation' })).toBeHidden();
    },
    opener: async (page) => {
      await asUser(page, { ofServer: { depaper_version: '0.1.0', version: '3.6.3' } });
      await page.goto('dashboard');
      const menu = page.getByRole('button', { name: 'Open the navigation' });
      const opener = page.getByRole('button', { name: /^Version .*0\.1\.0/ });
      await expect(menu.or(opener).first()).toBeVisible();
      if (await menu.isVisible()) await menu.click();
      return opener;
    },
  },
  arrange: {
    opener: async (page) => {
      await ownArchive(page);
      const names = ['Bills', 'Contracts of the house and everything that belongs to them'];
      const ids: number[] = [];
      for (const name of names) {
        const answer = await page.request.post('api/saved_views/', { data: { name, filter_rules: [] } });
        ids.push((await answer.json()).id);
      }
      const saved_views = { sidebar_views_visible_ids: ids };
      await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
      await page.goto('dashboard');
      const menu = page.getByRole('button', { name: 'Open the navigation' });
      const opener = page.getByRole('button', { name: 'Arrange the navigation' });
      await expect(menu.or(opener).first()).toBeVisible();
      if (await menu.isVisible()) await menu.click();
      return opener;
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('grid', { name: 'Order of the saved views' })).toBeVisible();
      // On a phone, the menu fades out behind the dialog.
      await expect(page.getByRole('dialog', { name: 'Main navigation' })).toHaveCount(0);
    },
  },
  'new-correspondent': newLabel('New correspondent'),
  'new-type': newLabel('New document type'),
  'new-path': newLabel('New storage path'),
  'new-tag': newLabel('New tag'),
  'edit-tag': editLabel('tags', 'Car'),
  'edit-correspondent': editLabel('correspondents', 'Fjord Bank'),
  'edit-type': editLabel('documenttypes', 'Invoice'),
  'edit-path': editLabel('storagepaths', 'House'),
  'labels-ask': {
    opener: async (page) => {
      await page.goto('attributes/tags');
      await page.getByRole('row', { name: /^Flat/ }).locator('label').click();
      return page.getByRole('button', { name: 'Delete', exact: true });
    },
    open: press,
  },
  'new-field': {
    opener: async (page) => {
      await document(page);
      return page.getByRole('button', { name: 'Add a field' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await page.getByRole('button', { name: 'New custom field' }).press('Enter');
    },
  },
  'edit-field': {
    opener: async (page) => {
      await page.goto('attributes/customfields');
      return page.getByRole('button', { name: 'Payment', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      const choices = page.getByRole('group', { name: 'Choices' });
      await choices.getByRole('textbox').nth(0).fill('');
      await choices.getByRole('button', { name: 'Add a choice' }).click();
      await page.keyboard.type((await choices.getByRole('textbox').nth(1).inputValue()) || 'Twice');
      await expect(choices.getByText('This choice needs a name.')).toBeVisible();
    },
  },
  'new-user': {
    opener: async (page) => {
      await page.goto('usersgroups');
      return page.getByRole('button', { name: 'New user' });
    },
    open: press,
  },
  'edit-user': {
    opener: async (page) => {
      await page.goto('usersgroups');
      return page.getByRole('button', { name: 'bert', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('textbox', { name: 'User name' })).toHaveValue('bert');
    },
  },
  'new-group': {
    opener: async (page) => {
      await page.goto('usersgroups');
      return page.getByRole('button', { name: 'New group' });
    },
    open: press,
  },
  'edit-group': {
    opener: async (page) => {
      await page.goto('usersgroups');
      return page.getByRole('button', { name: 'Family', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('textbox', { name: 'Name', exact: true })).toHaveValue('Family');
    },
  },
  'new-mail-account': {
    opener: async (page) => {
      await page.goto('mail');
      return page.getByRole('button', { name: 'New mail account' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      const dialog = page.getByRole('dialog', { name: 'New mail account' });
      await dialog.getByLabel('Mail server').fill('imap.example.org');
      await dialog.getByLabel('User name').fill('anna@example.org');
      await dialog.getByRole('textbox', { name: 'Password' }).fill('right');
      await dialog.getByRole('button', { name: 'Test the connection' }).press('Enter');
      await expect(dialog.getByText('The connection works.')).toBeVisible();
    },
  },
  'edit-mail-account': {
    opener: async (page) => {
      await page.goto('mail');
      return page.getByRole('button', { name: 'Home invoices', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('textbox', { name: 'Name', exact: true })).toHaveValue('Home invoices');
    },
  },
  'new-mail-rule': {
    opener: async (page) => {
      await page.goto('mail');
      return page.getByRole('button', { name: 'New mail rule' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      const dialog = page.getByRole('dialog', { name: 'New mail rule' });
      await dialog.getByRole('button', { name: /^Mark it as read/ }).press('Enter');
      await page.getByRole('option', { name: 'Delete the mail' }).press('Enter');
      await expect(dialog.getByText(/this rule deletes every mail/)).toBeVisible();
    },
  },
  'edit-mail-rule': {
    opener: async (page) => {
      await page.goto('mail');
      return page.getByRole('button', { name: 'Everything else', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('textbox', { name: 'Folder for these mails' })).toHaveValue('Archive/2026');
    },
  },
  'mail-turn-on-ask': {
    opener: async (page) => {
      await ownArchive(page);
      await page.setViewportSize({ width: 1024, height: 900 });
      await page.goto('mail');
      return page.getByRole('checkbox', { name: /Everything else\W* is on$/ });
    },
    open: async (page, opener) => {
      await opener.press('Space');
      await expect(page.getByRole('alertdialog')).toContainText('this rule moves every mail');
    },
  },
  'workflow-turn-on-ask': {
    opener: async (page) => {
      await ownArchive(page);
      await page.setViewportSize({ width: 1024, height: 900 });
      await page.goto('workflows');
      return page.getByRole('checkbox', { name: /Clean up\W* is on$/ });
    },
    open: async (page, opener) => {
      await opener.press('Space');
      await expect(page.getByRole('alertdialog')).toContainText('moves every document to the trash');
    },
  },
  'new-ocr-template': {
    opener: async (page) => {
      await page.goto('ocr-templates');
      return page.getByRole('button', { name: 'New OCR template' });
    },
    open: async (page, button) => {
      await button.press('Enter');
      await expect(page.getByRole('textbox', { name: 'Name', exact: true })).toBeVisible();
    },
  },
  'edit-ocr-template': {
    opener: async (page) => {
      await ownArchive(page);
      const data = {
        name: 'House bills',
        owner: 1,
        source_width: 800,
        source_height: 1000,
        zones: [
          {
            id: 1,
            x: 50,
            y: 100,
            width: 340,
            height: 50,
            page: 1,
            order: 0,
            target: 'title',
            name: 'Number',
            custom_field: null,
            transform: 'strip',
            ocr_language: 'eng',
            date_format: '',
            validation_regex: '',
            zone_source_width: 800,
            zone_source_height: 1000,
          },
        ],
      };
      expect((await page.request.post('api/ocr_templates/', { data })).ok()).toBe(true);
      await page.goto('ocr-templates');
      return page.getByRole('button', { name: 'House bills', exact: true });
    },
    open: async (page, button) => {
      await button.press('Enter');
      await page.getByRole('tab', { name: 'Zones', exact: true }).press('Enter');
      await expect(page.getByRole('textbox', { name: 'Zone name' })).toHaveValue('Number');
    },
  },
  'new-workflow': {
    opener: async (page) => {
      await page.goto('workflows');
      return page.getByRole('button', { name: 'New workflow' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      const dialog = page.getByRole('dialog', { name: 'New workflow' });
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('Bills');
      await dialog.getByRole('button', { name: 'Add a trigger' }).press('Enter');
      await dialog.getByRole('button', { name: 'Add an action' }).press('Enter');
      await dialog.getByRole('button', { name: 'Create' }).press('Enter');
      await expect(dialog.getByText(/Otherwise the workflow is for every file/)).toBeVisible();
    },
  },
  'edit-workflow': {
    opener: async (page) => {
      await page.goto('workflows');
      return page.getByRole('button', { name: 'Tell the accountant', exact: true });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      // The conditions, and a mail that nobody sends yet.
      for (const title of [/Document added/, /Send a mail/]) {
        const heading = page.getByRole('dialog').getByRole('heading', { level: 4, name: title });
        await heading.click();
      }
      await expect(page.getByRole('textbox', { name: 'Recipients' })).toBeVisible();
    },
  },
  'mail-records-of': fromMailRule('Processed mails', (page) =>
    expect(page.getByRole('dialog').getByRole('row')).toHaveCount(51),
  ),
  'access-title': {
    opener: async (page) => {
      await document(page);
      return page.getByRole('button', { name: 'Owner and access' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByRole('group', { name: 'Who may see it' })).toBeVisible();
    },
  },
  'access-title-many': {
    opener: async (page) => {
      await page.goto('parts');
      return page.getByRole('button', { name: 'Share many objects' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await page.getByRole('checkbox', { name: /^Keep the present access/ }).press('Space');
      await expect(page.getByText('these objects become visible for all users')).toBeVisible();
    },
  },
  'bulk-question': {
    opener: async (page) => {
      await actionsOfSelection(page);
      const bar = page.getByRole('region', { name: 'Change the selected documents' });
      const tags = bar.getByRole('button', { name: 'Tags', exact: true });
      const all = bar.getByRole('button', { name: 'Change', exact: true });
      await expect(tags.or(all)).toBeVisible();
      return (await all.isVisible()) ? all : tags;
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      const inMenu = page.getByRole('menuitem', { name: 'Tags' });
      const entry = page.getByRole('option', { name: 'Car' });
      await expect(inMenu.or(entry)).toBeVisible();
      if (await inMenu.isVisible()) await inMenu.press('Enter');
      await page.getByRole('searchbox', { name: /^Search in/ }).fill('car');
      await expect(page.getByRole('option')).toHaveCount(1);
      await page.keyboard.press('Enter');
      await page.getByRole('button', { name: 'Apply' }).press('Enter');
    },
  },
  'share-title': {
    opener: async (page) => {
      await ownArchive(page);
      // One without the document for its creator, one that never ends, and one of the user.
      const url = new URL('/', test.info().project.use.baseURL).href;
      const cookie = { name: 'test_rights', url };
      await page.context().addCookies([{ ...cookie, value: '2.add_sharelink' }]);
      await page.request.post('api/share_links/', { data: { document: 101 } });
      await page.context().clearCookies({ name: cookie.name });
      const expiration = new Date(Date.now() + 3 * 24 * 60 * 60 * 1000).toISOString();
      await page.request.post('api/share_links/', { data: { document: 101, expiration } });
      await page.goto('documents/101/details');
      return page.getByRole('button', { name: 'Share links' });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByText('the user who made it cannot open the document')).toBeVisible();
    },
  },
  'shares-ask': {
    opener: async (page) => {
      await ownArchive(page);
      await page.request.post('api/share_links/', { data: { document: 101 } });
      await page.goto('share-links');
      return page.getByRole('button', { name: /^Delete the link: / });
    },
    // The arrows lead the keyboard to a button of a row, as in the lists of the labels.
    open: (_, opener) => opener.click(),
  },
  'share-address': {
    opener: async (page) => {
      await ownArchive(page);
      await withoutClipboard(page);
      await page.request.post('api/share_links/', { data: { document: 101 } });
      await page.goto('share-links');
      return page.getByRole('button', { name: /^Copy the address: / });
    },
    open: async (page, opener) => {
      await opener.click();
      await expect(page.getByRole('textbox', { name: 'Address of the link' })).toBeFocused();
    },
  },
  'bundle-restore': {
    opener: async (page) => {
      await ownArchive(page);
      await page.request.post('api/share_link_bundles/', { data: { document_ids: [101, 102] } });
      await page.route('**/api/share_link_bundles/**', async (route) => {
        const response = await route.fetch();
        const json = await response.json();
        const entry = json.results?.[0] ?? json;
        entry.status = 'failed';
        entry.last_error = {
          bundle_id: entry.id,
          exception_type: 'QuarantinedBundle',
          message: null,
          timestamp: null,
        };
        await route.fulfill({ response, json });
      });
      await page.goto('share-links?type=bundles');
      return page.getByRole('button', { name: /^Pack again: / });
    },
    open: (_, opener) => opener.click(),
  },
  'bundle-why': {
    opener: async (page) => {
      await ownArchive(page);
      await brokenBundle(page);
      await page.goto('share-links?type=bundles');
      return page.getByRole('button', { name: /^Why it failed: / });
    },
    open: async (page, opener) => {
      await opener.click({ timeout: 15_000 });
      await expect(page.getByText('FileMissing')).toBeVisible();
    },
  },
  'bundle-title': fromActions(2, 'Share as one link', (page) =>
    expect(page.getByText('The server packs the files into one ZIP file')).toBeVisible(),
  ),
  'zip-question': fromActions(2, 'Download', (page) =>
    expect(page.getByText('The files come as one ZIP file')).toBeVisible(),
  ),
  'mail-question': fromActions(2, 'Send by e-mail', (page) =>
    expect(page.getByText('Not every document has an archive version')).toBeVisible(),
  ),
  'turn-question': fromActions(1, 'Turn', async (page) => {
    await page.getByRole('button', { name: 'Turn right' }).press('Enter');
    await expect(page.getByText('Turned right by 90 degrees')).toBeVisible();
  }),
  'join-question': fromActions(2, 'Join', (page) =>
    expect(page.getByRole('grid', { name: 'Order of the pages' }).getByRole('row')).toHaveCount(2),
  ),
  'view-delete-title': {
    opener: async (page) => {
      await ownArchive(page);
      await page.goto('savedviews');
      return page.getByRole('button', { name: /^Delete the view/ });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      await expect(page.getByText('so all users lose it')).toBeVisible();
    },
    // The lists with the fields are behind the dialog, where nobody can reach an entry.
    accepted: ['^aria_child_tabbable:'],
  },
  'read-question': fromActions(2, 'Read again', (page) =>
    expect(page.getByText('Nobody can stop this after it has begun')).toBeVisible(),
  ),
  'zones-unsaved': {
    opener: async (page) => {
      await ownArchive(page);
      await asUser(page, { ofServer: { zone_ocr: true } });
      await page.route('**/api/ocr_templates/?**', (route) =>
        route.fulfill({
          json: { count: 1, results: [{ id: 7, name: 'Boiler service', enabled: true }], next: null },
        }),
      );
      await page.goto('documents/101/details');
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      return page.getByRole('button', { name: 'Actions', exact: true });
    },
    open: fromMenu('Read form fields'),
  },
  'zones-question': fromActions(
    2,
    'Read form fields',
    (page) => expect(page.getByRole('combobox', { name: 'Template' })).toBeVisible(),
    async (page) => {
      await asUser(page, { ofServer: { zone_ocr: true } });
      await page.route('**/api/ocr_templates/?**', (route) =>
        route.fulfill({
          json: { count: 1, results: [{ id: 7, name: 'Boiler service', enabled: true }], next: null },
        }),
      );
    },
  ),
  'run-question': fromActions(
    2,
    'Run a workflow',
    (page) => expect(page.getByLabel('Ignore the filters')).toBeVisible(),
    async (page) => {
      const data = { enabled: true, triggers: [{ type: 5 }] };
      expect((await page.request.patch('api/workflows/3/', { data })).ok()).toBe(true);
    },
  ),
  'delete-question': fromActions(2, 'Delete', (page) =>
    expect(page.getByText('They go to the trash with all their versions')).toBeVisible(),
  ),
  'remove-hidden-title': {
    opener: async (page) => {
      await page.goto('parts');
      return page.getByRole('row', { name: /private tags/ });
    },
    open: (_, opener) => opener.press('Delete'),
  },
  'settings-switch-title': {
    opener: async (page) => {
      await page.goto('settings/notifications');
      await page.getByRole('checkbox', { name: 'Tell me when a file is in the archive' }).press('Space');
      return page.getByRole('link', { name: 'General', exact: true });
    },
    open: press,
  },
  'delete-title': {
    opener: async (page) => {
      await document(page);
      return page.getByRole('button', { name: 'Delete this document' });
    },
    open: press,
  },
  'note-delete-title': {
    opener: async (page) => {
      await openNotes(page);
      return page.getByRole('button', { name: /^Delete note: / }).first();
    },
    open: press,
  },
  'tasks-ask': {
    opener: async (page) => {
      await ownArchive(page);
      await page.goto('tasks');
      return page.getByRole('button', { name: isNarrow(page) ? 'Actions' : /^Dismiss all/ });
    },
    open: async (page, opener) => {
      await opener.press('Enter');
      if (isNarrow(page)) await page.getByRole('menuitem', { name: /^Dismiss all/ }).press('Enter');
    },
  },
  'trash-ask': {
    opener: async (page) => {
      await ownTrash(page, 3);
      await page.goto('trash');
      return page.getByRole('button', { name: 'Empty the trash' });
    },
    open: press,
  },
  'trash-ask-restore': {
    opener: async (page) => {
      await ownTrash(page, 3);
      await page.goto('trash');
      return page.getByRole('button', { name: 'Restore all' });
    },
    open: press,
  },
  print: {
    opener: async (page) => {
      const phrase = randomBytes(6).toString('hex');
      const file = createPdf('Payslip', 'Depaper', 1, { phrase });
      await page.route('**/api/documents/*/preview/*', (route) =>
        route.fulfill({ body: Buffer.from(file), contentType: 'application/pdf' }),
      );
      await page.goto(`documents/${ownDocument(29)}/details`);
      return page.getByRole('button', { name: 'Print' });
    },
    open: press,
  },
  'save-view-title': {
    opener: async (page) => {
      await openList(page);
      return page.getByRole('main').getByRole('button', { name: 'Saved views' });
    },
    open: fromMenu('Save as a new view'),
  },
  'open-ask': {
    opener: async (page) => {
      await document(page);
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      return page.getByRole('button', { name: 'Back to the list', exact: true });
    },
    open: press,
  },
  'open-ask-all': {
    opener: async (page) => {
      await page.goto('documents?sort=title');
      await page.locator('[data-document]').first().getByRole('link').first().click();
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      await page.getByRole('button', { name: 'Next document' }).click();
      const menu = page.getByRole('button', { name: 'Open the navigation' });
      if (await menu.isVisible()) await menu.click();
      return page.getByRole('button', { name: 'Close all documents' });
    },
    open: async (page, opener) => {
      await press(page, opener);
      await expect(page.getByRole('alertdialog')).toBeVisible();
      await expect(page.getByRole('dialog', { name: 'Main navigation' })).toHaveCount(0);
    },
  },
  'open-ask-sign-out': {
    opener: async (page) => {
      await document(page);
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      return page.getByRole('button', { name: /your account/ });
    },
    open: fromMenu('Sign out'),
  },
  'unsaved-title': {
    opener: async (page) => {
      await asUser(page, { settings: {} });
      await page.goto('settings/notifications');
      await page
        .getByRole('checkbox', { name: 'Tell me when a file could not be added', exact: true })
        .press('Space');
      return page.getByRole('button', { name: /your account/ });
    },
    open: fromMenu('Sign out'),
  },
  'signed-out': {
    opener: async (page) => {
      await document(page);
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      await page.route('**/api/**', (route) => route.fulfill({ status: 401, json: {} }));
      return page.getByRole('button', { name: 'Save', exact: true });
    },
    open: press,
  },
};

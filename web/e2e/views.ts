import { randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { pages as table } from '../src/pages/table.ts';
import { asUser, expect, ownDocument, ownUser, showAs } from './test.ts';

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

/**
 * React Aria makes the title the header of its row, so that a screen reader says it in
 * every column. HTML wants a `th` for that, and React Aria has a `td`. Browsers and
 * screen readers go by the role.
 */
const rowHeaders = ['^table_aria_descendants: .*<td [^>]*role="rowheader"'];

/** The box of a row gets its name from `aria-labelledby`: "Select", and the title. Its label is only the place to press. */
const rowChecks = ['^label_content_exists: .*_row_'];

export interface View {
  name: string;
  prepare: (page: Page) => Promise<void>;
  accepted?: string[];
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
  'settings/:section': 'settings/general',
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
];

/** All planned pages are the same page with another name. One of them stands for all in the slow checks. */
export const differentAddresses = addresses.filter(
  (address) =>
    !planned.slice(1).some(({ path }) => path === address) && !/^(?:view|settings)\//.test(address),
);

/**
 * A list with a second page, in which each document has another title. The controls of a document have its title
 * in their names, and the invented archive has many documents with the same one.
 */
export async function openList(page: Page, settings: object = {}): Promise<void> {
  const answer = await page.request.get('api/documents/?page_size=400&fields=id,title');
  const { results }: { results: { id: number; title: string }[] } = await answer.json();
  const ids = [...new Map(results.map(({ id, title }) => [title, id])).values()].slice(0, 30);
  const shown = { documentListSize: 25, ...settings };
  await asUser(page, { settings: shown });
  await page.goto(`documents?id__in=${ids.join()}`);
  await expect(page.locator('[data-document]')).toHaveCount(shown.documentListSize);
}

/** Opens a page and waits for what it shows. */
export async function openPage(page: Page, address: string): Promise<void> {
  if (address === 'documents') return openList(page);
  await page.goto(address);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.locator('main [aria-busy=true]')).toHaveCount(0);
  if (address.startsWith('documents/'))
    await expect(page.locator('[data-page-ready], .textLayer, form').first()).toBeAttached();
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

const documentViews: View[] = [
  {
    name: 'the document list as a table',
    accepted: [...rowHeaders, ...rowChecks],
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
  },
  {
    name: 'the open filter by tags',
    accepted: behindOpenChoices,
    prepare: async (page) => {
      await openList(page);
      const tags = page.getByRole('button', { name: /^Tags/ });
      const more = page.getByRole('button', { name: 'More filters' });
      await expect(tags.or(more)).toBeVisible();
      // A phone shows the menu only on request.
      if (await more.isVisible()) await more.click();
      await tags.click();
      await expect(page.getByRole('option').first()).toBeVisible();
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
      await expect(page.getByRole('option', { name: 'Warranty' })).toBeVisible();
      // With a finger, React Aria waits for the keyboard of the phone before it shows the list.
      await expect(page.locator('[data-trigger=ComboBox]')).toHaveCSS('opacity', '1');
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
];

/** States of the pages that need more than an address. */
export const views: View[] = [...documentViews, ...parts];

/** Files with a dialog of React Aria itself, for example in a popover, and the view that opens it. */
export const popovers: Record<string, string> = {
  'documents/filters/choice-menu.tsx': 'the open filter by tags',
  'documents/list/parts.tsx': 'the dates of a card',
  'frame/bell.tsx': 'the list of notifications',
  'frame/frame.tsx': 'the navigation with icons only, and the one of a phone',
  'parts/date-field.tsx': 'a document with an open calendar',
  // It is the dialog that all others use.
  'parts/dialog.tsx': 'the common parts',
};

export interface DialogView {
  /** Goes to the page and finds the control that opens the dialog. The focus has to come back to it. */
  opener: (page: Page) => Promise<Locator>;
  open: (page: Page, opener: Locator) => Promise<void>;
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

/** Each dialog of the interface, under the name of its title in the catalog. */
export const dialogs: Record<string, DialogView> = {
  account: { opener: userMenu, open: fromMenu('Your account') },
  'language-and-dates': { opener: userMenu, open: fromMenu('Language and dates') },
  keyboard: { opener: userMenu, open: fromMenu('Keyboard') },
  'new-correspondent': newLabel('New correspondent'),
  'new-type': newLabel('New document type'),
  'new-tag': newLabel('New tag'),
  'delete-title': {
    opener: async (page) => {
      await document(page);
      return page.getByRole('button', { name: 'Delete this document' });
    },
    open: press,
  },
  print: {
    opener: async (page) => {
      const phrase = randomBytes(6).toString('hex');
      const file = createPdf('Payslip', 'Depaper', 1, { phrase });
      await page.route('**/api/documents/*/preview/', (route) =>
        route.fulfill({ body: Buffer.from(file), contentType: 'application/pdf' }),
      );
      await page.goto(`documents/${ownDocument(29)}/details`);
      return page.getByRole('button', { name: 'Print' });
    },
    open: press,
  },
  'unsaved-title': {
    opener: async (page) => {
      await document(page);
      await page.getByRole('textbox', { name: 'Title' }).fill('Not saved');
      return page.getByRole('link', { name: /, to the dashboard$/ });
    },
    open: press,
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

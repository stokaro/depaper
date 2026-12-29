import type { Page } from '@playwright/test';
import { asUser, comeBack, documentCount, expect, ownArchive, test } from './test.ts';

/** Links for people without an account, to one document and to many (#161). */

const button = (page: Page) => page.getByRole('button', { name: 'Share links' });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Share links' });
const links = (page: Page) =>
  dialog(page).getByRole('region', { name: 'Links to this document' }).getByRole('listitem');
const create = (page: Page) => dialog(page).getByRole('button', { name: 'Create and copy' });
const bundle = (page: Page) => page.getByRole('dialog', { name: /^One link to/ });

/** The browsers of the tests differ in what a page may do with the clipboard. So each test says what it needs. */
const clipboard = (page: Page, isAllowed: boolean) =>
  page.addInitScript((isAllowed) => {
    const seen: string[] = [];
    Object.assign(window, { copied: seen });
    const refuse = () => Promise.reject(new DOMException('No', 'NotAllowedError'));
    const value = {
      writeText: async (text: string) => (isAllowed ? void seen.push(text) : refuse()),
      write: async ([item]: ClipboardItem[]) => {
        if (!isAllowed) return refuse();
        const blob = await item?.getType('text/plain');
        seen.push((await blob?.text()) ?? '');
      },
    };
    Object.defineProperty(navigator, 'clipboard', { value, configurable: true });
    document.execCommand = () => false;
  }, isAllowed);
const copied = (page: Page) => page.evaluate(() => (window as unknown as { copied: string[] }).copied);

async function open(page: Page, id = 101): Promise<void> {
  await page.goto(`documents/${id}/details`);
  await button(page).click();
  await expect(dialog(page)).toBeVisible();
}

async function choosePeriod(page: Page, name: string | RegExp): Promise<void> {
  await page.getByRole('button', { name: /The link ends$/ }).click();
  await page.getByRole('option', { name }).click();
}

test.describe('the links to one document', () => {
  test.beforeEach(({ page }) => ownArchive(page));

  test('the file is chosen before the dialog has loaded', async ({ page }) => {
    await clipboard(page, true);
    let release = () => {};
    const ready = new Promise<void>((done) => {
      release = done;
    });
    const script = '**/assets/share-dialog-*.js';
    await page.route(script, async (route) => {
      await ready;
      await route.continue();
    });
    await page.goto('documents/101/content');
    const loading = page.waitForRequest(script);
    await button(page).click();
    await loading;
    try {
      const document = { name: 'signed.pdf', mimeType: 'application/pdf', buffer: Buffer.from('new') };
      await page.request.post('api/documents/101/update_version/', { multipart: { document } });
      await page.request.patch('api/documents/101/', { data: { content: 'The signed version' } });
      await comeBack(page);
      await expect(page.getByRole('textbox', { name: 'Content' })).toHaveValue('The signed version');
    } finally {
      release();
    }
    const asked = page.waitForRequest((request) => request.method() === 'POST');
    await create(page).click();
    expect(new URL((await asked).url()).pathname).toMatch(/\/documents\/101\/share_links\/create\/$/);
  });

  test('a link to the original always names the displayed file', async ({ page }) => {
    await clipboard(page, true);
    const document = { name: 'signed.pdf', mimeType: 'application/pdf', buffer: Buffer.from('new') };
    await page.request.post('api/documents/101/update_version/', { multipart: { document } });
    await page.goto('documents/101/details');
    await page.getByRole('button', { name: /File versions/ }).click();
    await page.getByRole('menuitemradio', { name: /Original/ }).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await expect(button(page)).toBeVisible({ timeout: 3000 });
    await button(page).click();
    await expect(dialog(page).getByText(/New uploads will not change this link/)).toBeVisible();
    const asked = page.waitForRequest((request) => request.method() === 'POST');
    await create(page).click();
    expect(new URL((await asked).url()).pathname).toMatch(/\/documents\/101\/share_links\/create\/$/);
    await expect(links(page)).toContainText(/Always the version \W*101/);
  });

  test('a new link is copied, stands in the list, and goes away in two steps', async ({ page, baseURL }) => {
    await clipboard(page, true);
    await open(page);
    await expect(dialog(page).getByText('There is no link yet.')).toBeVisible();
    const asked = page.waitForRequest((request) => request.method() === 'POST');
    await create(page).click();
    const request = await asked;
    const { expiration, file_version } = request.postDataJSON();
    // It has no archive version.
    expect(new URL(request.url()).pathname).toMatch(/\/documents\/101\/share_links\/create\/$/);
    expect(file_version).toBe('original');
    const days = (Date.parse(expiration) - Date.now()) / (24 * 60 * 60 * 1000);
    expect(days).toBeCloseTo(7, 1);
    await expect(dialog(page).getByText('its address is in the clipboard')).toBeVisible();
    await expect(links(page)).toHaveCount(1);
    await expect(links(page)).toContainText(/Ends in \W*7\W* days/);
    const [address = ''] = await copied(page);
    expect(address).toMatch(/\/share\/Link0+1$/);
    expect(address.startsWith(new URL('share/', baseURL).href)).toBe(true);

    await links(page)
      .getByRole('button', { name: /^Copy the address/ })
      .click();
    await expect.poll(() => copied(page)).toEqual([address, address]);

    const remove = links(page).getByRole('button', { name: /^Delete the link: / });
    await remove.click();
    await expect(links(page).getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(remove).toBeFocused();
    await expect(links(page)).toHaveCount(1);
    await remove.click();
    await links(page).getByRole('button', { name: 'Delete the link', exact: true }).click();
    await expect(links(page)).toHaveCount(0);
    await expect(dialog(page)).toBeVisible();
    // The focus stays in the dialog, so the keyboard goes on from there.
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await expect(button(page)).toBeFocused();
  });

  test('without the clipboard, the address is marked for copying by hand', async ({ page }) => {
    await clipboard(page, false);
    await open(page);
    await create(page).click();
    const field = dialog(page).getByRole('textbox', { name: 'Address of the link' });
    await expect(field).toBeFocused();
    const marked = await field.evaluate((input: HTMLInputElement) =>
      input.value.slice(input.selectionStart ?? 0, input.selectionEnd ?? 0),
    );
    expect(marked).toMatch(/^http.*\/share\/Link0+1$/);
    await expect(dialog(page).getByText('is in the clipboard')).toHaveCount(0);
  });

  test('the visitor gets the archive version, or the original if the user wants that', async ({ page }) => {
    await clipboard(page, true);
    const document = { name: 'archived.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-') };
    const update = () => page.request.post('api/documents/101/update_version/', { multipart: { document } });
    const first = await (await update()).json();
    await open(page);
    const files: string[] = [];
    await update();
    const shared: number[] = [];
    page.on('request', (request) => {
      if (request.method() === 'POST') {
        files.push(request.postDataJSON().file_version);
        shared.push(Number(new URL(request.url()).pathname.split('/').at(-4)));
      }
    });
    await create(page).click();
    await expect(links(page)).toHaveCount(1);
    await dialog(page).getByText('Archive version', { exact: true }).last().click();
    await create(page).click();
    await expect(links(page)).toHaveCount(2);
    expect(files).toEqual(['archive', 'original']);
    expect(shared).toEqual([first, first]);
    await expect(links(page)).toContainText(['Original', 'Archive version']);
  });

  test('a link without an end has a warning', async ({ page }) => {
    await clipboard(page, true);
    await open(page);
    const warning = dialog(page).getByText('works until somebody deletes it');
    await expect(warning).toHaveCount(0);
    await choosePeriod(page, 'Never');
    await expect(warning).toBeVisible();
    const asked = page.waitForRequest((request) => request.method() === 'POST');
    await create(page).click();
    expect((await asked).postDataJSON().expiration).toBeNull();
    await expect(links(page)).toContainText('Never ends');
  });

  test('the address has the name of the server that others know', async ({ page }) => {
    await clipboard(page, true);
    await page.route('**/api/ui_settings/', async (route) => {
      if (route.request().method() !== 'GET') return route.fallback();
      const response = await route.fetch();
      const answer = await response.json();
      answer.settings.public_address = 'https://archive.example.org/papers';
      await route.fulfill({ response, json: answer });
    });
    await open(page);
    await create(page).click();
    await expect
      .poll(() => copied(page))
      .toEqual([expect.stringMatching(/^https:\/\/archive\.example\.org\/papers\/share\/Link0+1$/)]);
  });

  test('the owner sees why the link of somebody else does not work', async ({ page }) => {
    const url = new URL('/', test.info().project.use.baseURL).href;
    const rights = { name: 'test_rights', url };
    const make = async (value: string) => {
      await page.context().addCookies([{ ...rights, value }]);
      const data = { document: 101, expiration: null };
      expect((await page.request.post('api/share_links/', { data })).ok()).toBe(true);
    };
    await make('2.add_sharelink');
    const account = { id: 3, username: 'carla' };
    const all = ['view_uisettings', 'view_document', 'change_document', 'view_sharelink'];
    await asUser(page, { ...account, permissions: [...all, 'delete_sharelink'] });
    await open(page);
    await expect(links(page)).toContainText('the user who made it cannot open the document anymore');
    await expect(links(page).getByRole('button', { name: /^Delete/ })).toBeVisible();
    await expect(create(page)).toHaveCount(0);

    // Without the right to manage it, the reason stays hidden.
    await page.context().addCookies([{ ...rights, value: ['3', ...all].join('.') }]);
    await open(page);
    await expect(links(page)).toContainText('Does not work');
    await expect(links(page)).not.toContainText('the user who made it');
    await expect(links(page).getByRole('button', { name: /^Delete/ })).toHaveCount(0);
  });

  test('a document grant is enough to see the links without global edit permission', async ({ page }) => {
    const mine = { id: 3, username: 'carla' };
    const permissions = ['view_uisettings', 'view_document', 'view_sharelink', 'add_sharelink'];
    expect((await page.request.post('api/share_links/', { data: { document: 101 } })).ok()).toBe(true);
    await clipboard(page, true);
    await asUser(page, { ...mine, permissions });
    await open(page);
    await expect(links(page)).toHaveCount(1);
    await create(page).click();
    await expect(links(page)).toHaveCount(2);
  });

  test('without the right for links, there is no button', async ({ page }) => {
    await asUser(page, {
      id: 3,
      username: 'carla',
      permissions: ['view_uisettings', 'view_document', 'change_document'],
    });
    await page.goto('documents/101/details');
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await expect(button(page)).toHaveCount(0);
  });

  test('a refused link says why, and two clicks make one link', async ({ page, expectedMessages }) => {
    expectedMessages.push(/status of 400/);
    await clipboard(page, true);
    await open(page);
    let isRefused = true;
    await page.route('**/api/documents/101/share_links/create/', (route) =>
      isRefused && route.request().method() === 'POST'
        ? route.fulfill({ status: 400, json: { document: ['This document is gone.'] } })
        : route.fallback(),
    );
    await create(page).click();
    await expect(dialog(page).getByText('This document is gone.')).toBeVisible();
    isRefused = false;
    await create(page).dblclick();
    await expect(links(page)).toHaveCount(1);
  });
});

test.describe('one link to many documents', () => {
  test.beforeEach(({ page }) => ownArchive(page));

  async function openBundle(page: Page, ids: readonly number[], key: 'p' | 'a' = 'p') {
    await page.goto(`documents?id__in=${ids.join()}`);
    await expect(page.locator('[data-document]')).toHaveCount(Math.min(ids.length, 50));
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press(key);
    await expect(documentCount(page)).toHaveText(/selected$/);
    const bar = page.getByRole('region', { name: 'Change the selected documents' });
    await bar.getByRole('button', { name: 'Actions' }).click();
    const action = page.getByRole('menuitem', { name: 'Share as one link …' });
    if (key === 'a' && ids.length > 50) {
      await expect(action).toBeDisabled();
      await expect(page.getByText('Select only the documents on this page to share one link.')).toBeVisible();
      return;
    }
    await action.click();
    await expect(bundle(page)).toBeVisible();
  }

  test('the dialog follows the work of the server until the file is ready', async ({ page }) => {
    await clipboard(page, true);
    const ids = Array.from({ length: 12 }, (_, index) => index + 1);
    const rename = async (title: string) =>
      expect((await page.request.patch('api/documents/1/', { data: { title } })).ok()).toBe(true);
    await rename('A large file');
    await openBundle(page, ids);
    const titles = bundle(page).getByRole('region', { name: 'Documents' });
    await expect(titles.getByRole('listitem')).toHaveCount(10);
    await expect(titles).toContainText(/And \W*2\W* more/);
    await choosePeriod(page, /^After \W*30\W* days$/);
    const asked = page.waitForRequest((request) => request.method() === 'POST');
    // The second click of a double click must not press "Close".
    await bundle(page).getByRole('button', { name: 'Create and copy' }).dblclick();
    const { document_ids, expiration_days, file_version } = (await asked).postDataJSON();
    expect([...document_ids].sort((one, other) => one - other)).toEqual(ids);
    expect([expiration_days, file_version]).toEqual([30, 'archive']);
    const state = bundle(page).getByRole('listitem').getByRole('status');
    await expect(state).toHaveText('The server packs the files');
    const pageLink = bundle(page).getByRole('link', { name: 'Share links' });
    await expect(pageLink).toHaveAttribute('href', /share-links\?type=bundles$/);
    await rename('A letter');
    await expect(state).toHaveText(/^Ready · \W*14\.3\W* MB$/, { timeout: 10_000 });
    await pageLink.focus();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/share-links\?type=bundles$/);
    expect(await copied(page)).toEqual([expect.stringMatching(/\/share\/Link0+1$/)]);
  });

  test('a filter covering more than one page cannot become a public ZIP', async ({ page }) => {
    await openBundle(
      page,
      Array.from({ length: 60 }, (_, index) => index + 1),
      'a',
    );
    await expect(bundle(page)).toHaveCount(0);
  });

  test('a creator without access to the list never polls a restricted URL', async ({ page }) => {
    await asUser(page, {
      id: 3,
      username: 'carla',
      permissions: ['view_uisettings', 'view_document', 'add_sharelinkbundle'],
    });
    let requests = 0;
    page.on('request', (request) => {
      if (request.method() === 'GET' && request.url().includes('/share_link_bundles/')) requests += 1;
    });
    await clipboard(page, true);
    await page.goto('documents?id__in=101,103');
    await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
    await page.getByRole('region', { name: 'Actions' }).getByRole('button', { name: 'Actions' }).click();
    await page.getByRole('menuitem', { name: 'Share as one link …' }).click();
    await bundle(page).getByRole('button', { name: 'Create and copy' }).click();
    await expect(bundle(page).getByText('You can close this dialog. The server goes on.')).toBeVisible();
    await expect(bundle(page).getByRole('link')).toHaveCount(0);
    expect(requests).toBe(0);
  });

  test('all matching documents on one page use the visible IDs', async ({ page }) => {
    await clipboard(page, true);
    const ids = Array.from({ length: 12 }, (_, index) => index + 1);
    await openBundle(page, ids, 'a');
    const asked = page.waitForRequest((request) => request.url().endsWith('/api/share_link_bundles/'));
    await bundle(page).getByRole('button', { name: 'Create and copy' }).click();
    expect((await asked).postDataJSON().document_ids.sort((a: number, b: number) => a - b)).toEqual(ids);
  });

  test('a failure has its reason, and the server can try again', async ({ page }) => {
    await clipboard(page, true);
    const data = { title: 'Without a file' };
    expect((await page.request.patch('api/documents/101/', { data })).ok()).toBe(true);
    await openBundle(page, [101, 102]);
    await bundle(page).getByRole('button', { name: 'Create and copy' }).click();
    await expect(bundle(page).getByText(/does not find the file of one/)).toBeVisible({ timeout: 10_000 });
    const title = { title: 'With a file' };
    expect((await page.request.patch('api/documents/101/', { data: title })).ok()).toBe(true);
    await bundle(page).getByRole('button', { name: 'Pack again' }).click();
    await expect(bundle(page).getByRole('listitem')).toContainText('Ready', { timeout: 10_000 });
    await bundle(page)
      .getByRole('button', { name: /^Delete the link: / })
      .click();
    await bundle(page).getByRole('button', { name: 'Delete the link', exact: true }).click();
    await expect(bundle(page)).toHaveCount(0);
  });

  test('without the right for bundles, the menu does not have it', async ({ page }) => {
    await asUser(page, {
      id: 3,
      username: 'carla',
      permissions: ['view_uisettings', 'view_document', 'view_sharelink', 'add_sharelink'],
    });
    await page.goto('documents?id__in=101,102');
    await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
    const bar = page.getByRole('region', { name: 'Actions' });
    await bar.getByRole('button', { name: 'Actions' }).click();
    await expect(page.getByRole('menuitem', { name: 'Download …' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Share as one link …' })).toHaveCount(0);
  });
});

test('a signed-in visitor learns that a link does not work', async ({ page, baseURL }) => {
  await page
    .context()
    .addCookies([{ name: 'depaper_notice', value: 'share-link-missing', url: baseURL ?? '' }]);
  await page.goto('documents');
  await expect(page.getByText('The share link does not work.')).toBeVisible();
  await page.reload();
  await expect(documentCount(page)).toBeVisible();
  await expect(page.getByText('The share link does not work.')).toHaveCount(0);
});

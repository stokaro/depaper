import type { Page } from '@playwright/test';
import { asUser, expect, ownArchive, test } from './test.ts';

/** The page with all share links (#219). */

const table = (page: Page) => page.getByRole('grid', { name: 'Share links' });
const rows = (page: Page) =>
  table(page)
    .getByRole('row')
    .filter({ has: page.getByRole('rowheader') });
const row = (page: Page, name: string | RegExp) => rows(page).filter({ hasText: name });
const tab = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Share links' }).getByRole('link', { name, exact: true });
const day = 24 * 60 * 60 * 1000;
const after = (days: number) => new Date(Date.now() + days * day).toISOString();

async function send(page: Page, path: string, data: object): Promise<number> {
  const answer = await page.request.post(`api/${path}/`, { data });
  expect(answer.status()).toBe(201);
  return (await answer.json()).id;
}
const link = (page: Page, document: number, expiration: string | null = null) =>
  send(page, 'share_links', { document, expiration });
const bundle = (page: Page, ...document_ids: number[]) => send(page, 'share_link_bundles', { document_ids });
const rename = async (page: Page, id: number, title: string) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data: { title } })).ok()).toBe(true);

test.beforeEach(({ page }) => ownArchive(page));

test('an empty tab says where links are made', async ({ page }) => {
  await page.goto('share-links');
  await expect(page.getByText('There is no link to a document.')).toBeVisible();
  await tab(page, 'Several documents').click();
  await expect(page).toHaveURL(/share-links\?type=bundles$/);
  await expect(page.getByText('There is no link to several documents.')).toBeVisible();
  await expect(tab(page, 'Several documents')).toHaveAttribute('aria-current', 'page');
  await expect(tab(page, 'One document')).not.toHaveAttribute('aria-current');
});

test('the list tells an ended link from one that never ends, and deletes one after a question', async ({
  page,
}) => {
  await rename(page, 101, 'Lease');
  await rename(page, 102, 'Water bill');
  await link(page, 101);
  await link(page, 102, after(-1));
  await page.goto('share-links');
  await expect(rows(page)).toHaveCount(2);
  await expect(row(page, 'Lease')).toContainText('Never ends');
  await expect(row(page, 'Water bill')).toContainText('Ended');
  await expect(row(page, 'Water bill').getByRole('button', { name: /^Copy the address/ })).toHaveCount(0);
  await expect(row(page, 'Lease').getByRole('link', { name: 'Lease' })).toHaveAttribute(
    'href',
    /\/documents\/101\/details$/,
  );

  await row(page, 'Lease')
    .getByRole('button', { name: /^Delete the link: / })
    .click();
  const question = page.getByRole('alertdialog', { name: 'Delete this link?' });
  await expect(question).toContainText('Lease');
  await question.getByRole('button', { name: 'Cancel' }).click();
  await expect(rows(page)).toHaveCount(2);
  await row(page, 'Lease')
    .getByRole('button', { name: /^Delete the link: / })
    .click();
  await question.getByRole('button', { name: 'Delete the link' }).click();
  await expect(rows(page)).toHaveCount(1);
  await expect(question).toHaveCount(0);
});

test('a withdrawn grant does not confirm deletion of a public link', async ({ page, expectedMessages }) => {
  expectedMessages.push(/status of 404/);
  const id = await link(page, 101);
  await page.goto('share-links');
  await rows(page)
    .getByRole('button', { name: /^Delete the link:/ })
    .click();
  await page.route(`**/api/share_links/${id}/`, (route) =>
    route.fulfill({ status: 404, json: { detail: 'Missing' } }),
  );
  const question = page.getByRole('alertdialog');
  await question.getByRole('button', { name: 'Delete the link' }).click();
  await expect(question).toContainText('The link may still work.');
  await expect(rows(page)).toHaveCount(1);
});

test('the order stays when the size of the page changes', async ({ page }) => {
  await Promise.all(Array.from({ length: 24 }, (_, index) => link(page, 101 + (index % 3))));
  for (const document of [101, 102, 103]) await link(page, document);
  await rename(page, 101, 'A first one');
  await rename(page, 102, 'B second one');
  await rename(page, 103, 'C third one');
  await page.goto('share-links');
  await expect(rows(page)).toHaveCount(25);
  await expect(page.getByText(/27\W* links/)).toBeVisible();
  // A new link is the first one, until the user wants another order.
  await expect(rows(page).first()).toContainText('C third one');
  const title = table(page).getByRole('columnheader', { name: 'Title' });
  await title.click();
  await expect(title).toHaveAttribute('aria-sort', 'ascending');
  await expect(rows(page).first()).toContainText('A first one');
  await page.getByRole('button', { name: 'Next page' }).click();
  await expect(rows(page)).toHaveCount(2);
  await page.getByRole('button', { name: /Rows on a page$/ }).click();
  const saved = page.waitForResponse(
    (answer) => answer.url().endsWith('/api/ui_settings/') && answer.request().method() === 'POST',
  );
  await page.getByRole('option', { name: '50' }).click();
  await saved;
  await expect(rows(page)).toHaveCount(27);
  await expect(page).toHaveURL(/share-links\?sort=document__title$/);
  await expect(rows(page).first()).toContainText('A first one');
  await page.reload();
  await expect(rows(page)).toHaveCount(27);
  // The other list has a size of its own.
  await tab(page, 'Several documents').click();
  await bundle(page, 101);
  await expect(page.getByRole('button', { name: /Rows on a page$/ })).toContainText('25', {
    timeout: 10_000,
  });
});

test('a ZIP file becomes ready without a reload, and then its address can be copied', async ({ page }) => {
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.assign(window, { copied: seen });
    const value = { writeText: async (text: string) => void seen.push(text) };
    Object.defineProperty(navigator, 'clipboard', { value });
  });
  await rename(page, 101, 'A large file');
  await bundle(page, 101, 102);
  await page.goto('share-links?type=bundles');
  const copy = rows(page).getByRole('button', { name: /^Copy the address: \W*ZIP file / });
  await expect(rows(page)).toContainText('The server packs the files');
  await expect(copy).toHaveCount(0);
  await rename(page, 101, 'A letter');
  await expect(rows(page)).toContainText('Ready', { timeout: 15_000 });
  await expect(rows(page)).toContainText(/2\W* documents/);
  await copy.click();
  await expect(page.getByText('The address is in the clipboard.')).toBeVisible();
  const copied = await page.evaluate(() => (window as unknown as { copied: string[] }).copied);
  expect(copied).toEqual([expect.stringMatching(/\/paperless\/share\/Link0+1$/)]);
});

test('the manual copy dialog closes after a refusal', async ({ page, expectedMessages }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { value: undefined });
    Object.defineProperty(Document.prototype, 'execCommand', { value: () => false });
  });
  await link(page, 101);
  await page.goto('share-links');
  await rows(page)
    .getByRole('button', { name: /^Copy the address/ })
    .click();
  const field = page.getByRole('textbox', { name: 'Address of the link' });
  await expect(field).toHaveValue(/\/paperless\/share\/Link0+1$/);
  await expect(field).toBeFocused();
  expectedMessages.push(/status of 403/);
  await page.route('**/api/share_links/**', (route) =>
    route.fulfill({ status: 403, json: { detail: 'Access withdrawn' } }),
  );
  await expect(field).toHaveCount(0, { timeout: 15_000 });
  await expect(rows(page)).toHaveCount(0);
});

test('a failure has its reason, and the server packs again', async ({ page }) => {
  await rename(page, 101, 'Without a file');
  await bundle(page, 101, 102);
  await page.goto('share-links?type=bundles');
  await expect(rows(page)).toContainText('does not find the file of one', { timeout: 15_000 });
  await rows(page)
    .getByRole('button', { name: /^Why it failed/ })
    .click();
  const why = page.getByRole('dialog', { name: 'Why there is no ZIP file' });
  await expect(why).toContainText('FileMissing: The file is not there.');
  await why.getByRole('button', { name: 'Close' }).click();
  await rename(page, 101, 'With a file');
  await rows(page)
    .getByRole('button', { name: /^Pack again/ })
    .click();
  await expect(rows(page)).toContainText('Ready', { timeout: 15_000 });
  await expect(rows(page).getByRole('button', { name: /^Why it failed/ })).toHaveCount(0);
});

test('a quarantined ZIP stays blocked until someone confirms the current documents', async ({ page }) => {
  const id = await bundle(page, 101, 102);
  let rebuilds = 0;
  let changed = false;
  await page.route('**/api/share_link_bundles/**', async (route) => {
    const request = route.request();
    if (request.method() === 'POST' && request.url().endsWith(`/${id}/rebuild/`)) rebuilds += 1;
    if (rebuilds || request.method() !== 'GET') {
      return route.fallback();
    }
    const response = await route.fetch();
    const json = await response.json();
    const entry = json.results?.[0] ?? json;
    if (changed) entry.documents = [101, 102, 103];
    entry.status = 'failed';
    if (entry.bundle_details) entry.bundle_details.state = 'failed';
    entry.last_error = { bundle_id: id, exception_type: 'QuarantinedBundle', message: null, timestamp: null };
    await route.fulfill({ response, json });
  });
  await page.goto('share-links?type=bundles');
  await expect(rows(page)).toContainText('The old ZIP could not be verified');
  await expect(rows(page).getByRole('button', { name: /^Copy the address/ })).toHaveCount(0);
  const review = rows(page).getByRole('button', { name: /^Pack again/ });
  await review.click();
  const dialog = page.getByRole('dialog', { name: 'Restore this public download?' });
  await expect(dialog).toContainText('101, 102');
  await expect(dialog).toContainText('newer versions');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  expect(rebuilds).toBe(0);
  await review.click();
  changed = true;
  await dialog.getByRole('button', { name: 'Rebuild and publish' }).click();
  await expect(dialog).toContainText('101, 102, 103');
  expect(rebuilds).toBe(0);
  await dialog.getByRole('button', { name: 'Rebuild and publish' }).click();
  await expect(rows(page)).toContainText('Ready', { timeout: 15_000 });
  expect(rebuilds).toBe(1);
  await expect(rows(page).getByRole('button', { name: /^Copy the address/ })).toBeVisible();
});

test.describe('with fewer rights', () => {
  const carla = { id: 3, username: 'carla', is_superuser: false };
  const usual = ['view_uisettings', 'view_document'];

  test('there is no button to delete', async ({ page }) => {
    await asUser(page, { ...carla, permissions: [...usual, 'view_sharelink', 'add_sharelink'] });
    await link(page, 101);
    await page.goto('share-links');
    await expect(rows(page)).toHaveCount(1);
    await expect(rows(page).getByRole('button', { name: /^Copy the address/ })).toBeVisible();
    await expect(rows(page).getByRole('button', { name: /^Delete/ })).toHaveCount(0);
    await expect(tab(page, 'Several documents')).toHaveCount(0);
  });

  test('the page opens with the only tab', async ({ page }) => {
    await asUser(page, { ...carla, permissions: [...usual, 'view_sharelinkbundle'] });
    await page.goto('share-links');
    await expect(page.getByText('There is no link to several documents.')).toBeVisible();
    await expect(tab(page, 'One document')).toHaveCount(0);
  });
});

test('an administrator sees who has made a link, and why it does not work', async ({ page }) => {
  const url = new URL('/', test.info().project.use.baseURL).href;
  await page.context().addCookies([{ name: 'test_rights', url, value: '2.add_sharelink' }]);
  await link(page, 101);
  await page.context().clearCookies({ name: 'test_rights' });
  await page.goto('share-links');
  await expect(rows(page)).toContainText(/By \W*bert/);
  await expect(rows(page)).toContainText('the user who made it cannot open the document anymore');
});

test('the actions fit into a window of 390 pixels', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await rename(
    page,
    101,
    'A letter about the lease of the flat with a very long title that needs many lines',
  );
  await link(page, 101, after(3));
  await bundle(page, 101, 102);
  for (const address of ['share-links', 'share-links?type=bundles']) {
    await page.goto(address);
    const remove = rows(page).getByRole('button', { name: /^Delete the link/ });
    await expect(remove).toBeInViewport({ ratio: 1 });
    if (address === 'share-links') await expect(rows(page)).toContainText('Archive version');
    const isScrolled = await page.evaluate(
      () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
    );
    expect(isScrolled).toBe(false);
  }
});

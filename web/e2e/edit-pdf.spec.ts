import { randomBytes } from 'node:crypto';
import type { Page } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { asUser, comeBack, expect, ownArchive, test } from './test.ts';
import { violations } from './violations.ts';

test.beforeEach(({ page }) => ownArchive(page));

const edit = (page: Page) => page.getByRole('button', { name: 'Edit PDF pages', exact: true });
const button = (page: Page, name: string | RegExp) =>
  page.getByRole('dialog').getByRole('button', { name, exact: true });
const save = (page: Page) => button(page, 'Confirm');
const editPath = /\/api\/documents\/101\/edit_pdf\/$/;
const unlockPath = /\/api\/documents\/101\/remove_password\/$/;

async function show(page: Page, count = 3) {
  const body = Buffer.from(createPdf('Original', 'Depaper', count));
  await page.route('**/download/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
  await page.goto('documents/101/details');
  await edit(page).click();
  await expect(page.getByRole('img', { name: /^Page \W*1\W*$/ })).toBeVisible();
}

test('the file toolbar takes one tab stop and returns focus after the PDF dialog', async ({
  page,
  browserName,
}) => {
  const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
  await page.goto('documents/101/details');
  const bar = page.getByRole('toolbar', { name: 'Document actions' });
  await expect(bar).toBeVisible();
  const download = bar.getByRole('button', { name: 'Download', exact: true });
  await bar.getByRole('button', { name: 'Print', exact: true }).press('ArrowRight');
  await expect(download).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(download).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(edit(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(edit(page)).toBeFocused();
  await page.keyboard.press(tab);
  await expect(page.getByRole('button', { name: 'Back to the list', exact: true })).toBeFocused();
});

test('split and turn the original PDF with the keyboard', async ({ page }) => {
  await show(page);
  await button(page, /Split after page \W*1/).press('Enter');
  await button(page, /Turn page \W*2\W* right/).press('Enter');
  await button(page, 'Next').press('Enter');
  await button(page, /Save as/).click();
  await expect(page.getByRole('option', { name: 'New version' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('checkbox', { name: /Copy fields/ })).toBeChecked();
  await expect(page.getByRole('checkbox', { name: /Move the original/ })).not.toBeChecked();
  const sent = page.waitForRequest(editPath);
  await save(page).press('Enter');
  expect((await sent).postDataJSON()).toEqual({
    documents: [101],
    current_version_id: 101,
    operations: [
      { page: 1, rotate: 0, doc: 0 },
      { page: 2, rotate: 90, doc: 1 },
      { page: 3, rotate: 0, doc: 1 },
    ],
    source_mode: 'explicit_selection',
    from_webui: true,
    update_document: false,
    include_metadata: true,
    delete_original: false,
  });
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(edit(page)).toBeVisible();
});

test('move and remove pages to make one new version', async ({ page }) => {
  await show(page);
  const up = button(page, /^Move .*Page \W*3\W* up/);
  const rows = page.getByRole('dialog').getByRole('row');
  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(2)).toBeFocused();
  for (let n = 0; n < 9 && !(await up.evaluate((el) => el === document.activeElement)); n++)
    await page.keyboard.press('Tab');
  await expect(up).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows.nth(1)).toHaveAccessibleName(/Page \W*3/);
  await expect(up).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows.first()).toHaveAccessibleName(/Page \W*3/);
  await button(page, /^Remove page \W*2/).press('Enter');
  await button(page, /^Split after page \W*3/).press('Enter');
  await button(page, /^Undo split after page \W*3/).press('Enter');
  await button(page, 'Next').click();
  await button(page, /Save as/).click();
  await page.getByRole('option', { name: 'New version' }).click();
  await expect(page.getByRole('checkbox', { name: /Move the original/ })).toHaveCount(0);
  const sent = page.waitForRequest(editPath);
  await save(page).click();
  expect((await sent).postDataJSON()).toMatchObject({
    update_document: true,
    delete_original: false,
    operations: [
      { page: 3, rotate: 0, doc: 0 },
      { page: 1, rotate: 0, doc: 0 },
    ],
  });
});

test('removing all pages and canceling never sends work', async ({ page }) => {
  const sent: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && editPath.test(request.url())) sent.push(request.url());
  });
  await show(page);
  await button(page, 'Select all pages').click();
  await button(page, 'Turn selected pages left').click();
  await button(page, 'Remove selected pages').click();
  await expect(button(page, 'Next')).toBeDisabled();
  await page.keyboard.press('Escape');
  const question = page.getByRole('alertdialog');
  await question.getByRole('button', { name: 'Keep editing' }).click();
  await button(page, 'Reset pages').click();
  await expect(button(page, 'Next')).toBeEnabled();
  await button(page, 'Cancel').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(sent).toEqual([]);
});

test('password removal requires a successful preview and explicit confirmation', async ({ page }) => {
  const phrase = randomBytes(12).toString('hex');
  const body = Buffer.from(createPdf('Protected', 'Depaper', 2, { phrase }));
  await page.route('**/preview/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
  const requests: string[] = [];
  page.on('request', (r) => requests.push(r.url() + (unlockPath.test(r.url()) ? '' : r.postData())));
  await page.goto('documents/101/preview');
  const password = page.getByLabel('Password of the file');
  const unlock = page.getByRole('button', { name: 'Remove PDF password', exact: true });
  await expect(password).toBeVisible();
  await expect(page.getByText(/Only confirming password removal sends it/)).toBeVisible();
  await expect(unlock).toHaveCount(0);
  await password.fill(phrase);
  await password.press('Enter');
  await unlock.click();
  await expect(page.getByRole('dialog')).toContainText('Confirming sends the password to Depaper');
  await expect(button(page, /Save as/)).toContainText('New version');
  await button(page, 'Cancel').click();
  expect(requests.some((url) => unlockPath.test(url))).toBe(false);
  await unlock.click();
  const sent = page.waitForRequest(unlockPath);
  await save(page).click();
  expect((await sent).postDataJSON()).toMatchObject({
    password: phrase,
    documents: [101],
    source_mode: 'explicit_selection',
    update_document: true,
    delete_original: false,
  });
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(requests.some((url) => url.includes(phrase))).toBe(false);
  expect(await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]))).not.toContain(phrase);
});

test('a reader cannot start an edit', async ({ page }) => {
  await asUser(page, { permissions: ['view_document'] });
  await page.goto('documents/101/details');
  await expect(page.getByRole('button', { name: 'Download', exact: true })).toBeVisible();
  await expect(edit(page)).toHaveCount(0);
});

test('page controls fit on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await show(page);
  await expect
    .poll(() => page.getByRole('dialog').evaluate((el) => el.scrollWidth - el.clientWidth))
    .toBeLessThanOrEqual(1);
  await button(page, /^Turn page \W*1\W* left/).click();
  await button(page, /^Split after page \W*1/).click();
  await button(page, 'Next').click();
  await expect(save(page)).toBeInViewport();
  await button(page, 'Back').click();
  await expect(button(page, /^Undo split after page \W*1/)).toBeVisible();
});

test('only visible pictures of a long scan are drawn', async ({ page }) => {
  await show(page, 500);
  const pictures = page.getByRole('dialog').locator('canvas');
  expect(await pictures.count()).toBeLessThan(30);
  const grid = page.getByRole('grid', { name: 'Pages in the new order' });
  expect(await grid.getByRole('row').count()).toBeLessThan(30);
  await grid.getByRole('row').first().focus();
  await page.keyboard.press('End');
  await expect(page.getByRole('img', { name: /^Page \W*500\W*$/ })).toBeVisible();
  expect(await pictures.count()).toBeLessThan(30);
  await button(page, 'Select all pages').click();
  await button(page, 'Turn selected pages right').click();
  await button(page, 'Next').click();
  const sent = page.waitForRequest(editPath);
  await save(page).click();
  const plan = (await sent).postDataJSON().operations;
  expect(plan).toHaveLength(500);
  expect(plan[499]).toEqual({ page: 500, rotate: 90, doc: 0 });
});

test('closing a pending edit does not promise to cancel the task', async ({ page }) => {
  let finish = () => {};
  const waiting = new Promise<void>((resolve) => {
    finish = resolve;
  });
  await page.route(editPath, async (route) => {
    await waiting;
    await route.continue();
  });
  try {
    await show(page);
    await button(page, 'Next').click();
    const trash = page.getByRole('checkbox', { name: /Move the original/ });
    await trash.press('Space');
    await expect(trash).toBeChecked();
    const sent = page.waitForRequest(editPath);
    await save(page).click();
    expect((await sent).postDataJSON().delete_original).toBe(true);
    await expect(button(page, 'Cancel')).toHaveCount(0);
    await expect(page.getByRole('dialog')).toContainText('Closing this window will not stop the request');
    await button(page, 'Close').click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
  } finally {
    finish();
  }
});

test('Back asks before dropping a split', async ({ page }) => {
  const body = Buffer.from(createPdf('Original', 'Depaper', 3));
  await page.route('**/download/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
  await page.goto('documents?id__in=101');
  await page
    .locator('[data-document="101"]')
    .getByRole('link', { name: /^Open (?!the file)/ })
    .first()
    .click();
  await edit(page).click();
  await button(page, /Split after page \W*1/).click();
  await page.goBack();
  await page.getByRole('button', { name: 'Stay here' }).click();
  await expect(button(page, /Undo split after page \W*1/)).toBeVisible();
});

test('the native viewer gives a way to enter the password in Depaper', async ({ page }) => {
  await asUser(page, { settings: { document_details: { native_pdf_viewer: true } } });
  const body = Buffer.from(createPdf('Protected', 'Depaper', 2, { phrase: randomBytes(8).toString('hex') }));
  await page.route('**/download/*', (route) => route.fulfill({ body, contentType: 'application/pdf' }));
  await page.goto('documents/101/details');
  await edit(page).click();
  await expect(page.getByRole('dialog')).toContainText('Show PDF files with the viewer of your browser');
  await expect(button(page, 'Next')).toBeDisabled();
});

test('a later non-PDF upload cannot silently close or redirect an edit', async ({ page }) => {
  await show(page);
  await button(page, /Split after page \W*1/).click();
  const document = { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('New file') };
  expect(
    (await page.request.post('api/documents/101/update_version/', { multipart: { document } })).ok(),
  ).toBe(true);
  await comeBack(page);
  await expect(page.getByRole('dialog')).toContainText('The file or its document has changed');
  await expect(button(page, /Undo split after page \W*1/)).toBeVisible();
  await expect(button(page, 'Next')).toBeDisabled();
});

test('the preference and the version menu apply to the selected original', async ({ page }) => {
  await asUser(page, { settings: { document_editing: { default_edit_mode: 'update' } } });
  const document = { name: 'second.pdf', mimeType: 'application/pdf', buffer: Buffer.from('Other') };
  const version = await (
    await page.request.post('api/documents/101/update_version/', { multipart: { document } })
  ).json();
  await page.goto('documents/101/details');
  await page.getByRole('button', { name: /File versions/ }).click();
  await page.getByRole('menuitemradio', { name: /Original/ }).click();
  const get = page.waitForRequest(/\/api\/documents\/101\/download\//);
  await edit(page).click();
  const query = new URL((await get).url()).searchParams;
  expect(query.get('original')).toBe('true');
  expect(query.get('version')).toBe('101');
  await button(page, 'Next').click();
  await expect(button(page, /Save as/)).toContainText('New version');
  const sent = page.waitForRequest(editPath);
  await save(page).click();
  expect((await sent).postDataJSON()).toMatchObject({
    documents: [101],
    current_version_id: version,
    update_document: true,
    delete_original: false,
  });
});

test.describe('accessibility', () => {
  test('the editor, choices and discard question have names and contrast', async ({ page }) => {
    await show(page);
    await button(page, /^Turn page \W*1\W* left/).click();
    expect(await violations(page)).toEqual([]);
    await button(page, 'Next').click();
    expect(await violations(page)).toEqual([]);
    await button(page, 'Cancel').click();
    await expect(page.getByRole('alertdialog')).toBeVisible();
    expect(await violations(page)).toEqual([]);
  });
});

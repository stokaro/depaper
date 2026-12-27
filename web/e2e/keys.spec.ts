import type { Page } from '@playwright/test';
import {
  asUser,
  documentCount,
  expect,
  modKey,
  ownDocument,
  requestsOf,
  showAs,
  shownDocuments,
  test,
} from './test.ts';

const sixty = `documents?id__in=${Array.from({ length: 60 }, (_, index) => index + 100).join()}`;
const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const says = async (page: Page, wanted: string) =>
  expect
    .poll(async () => (await documentCount(page).textContent())?.replace(/[\u2066-\u2069]/g, ''))
    .toBe(wanted);
/** Opens the list with a key, so that no field has the focus. */
const openList = async (page: Page, address = sixty) => {
  await page.goto(address);
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
};
const keysIn = async (page: Page, group: string) => {
  const dialog = page.getByRole('dialog', { name: 'Keyboard' });
  // The browser loads it when it opens for the first time.
  await expect(dialog).toBeVisible();
  const part = dialog.locator('section').filter({
    has: page.getByRole('heading', { name: group, exact: true }),
  });
  return part
    .locator('dt')
    .evaluateAll((terms) =>
      terms.map((term) => [...term.querySelectorAll('kbd')].map((sign) => sign.textContent).join('+')),
    );
};

test('letters lead to the main pages', async ({ page }) => {
  await page.goto('dashboard');
  await expect(heading(page)).toHaveText('Dashboard');
  await page.keyboard.press('d');
  await expect(heading(page)).toHaveText('Documents');
  await page.keyboard.press('s');
  await expect(heading(page)).toHaveText('Settings');
  await page.keyboard.press('h');
  await expect(heading(page)).toHaveText('Dashboard');
});

test('a tag is found and chosen without a mouse', async ({ page }) => {
  await page.goto('dashboard');
  await expect(heading(page)).toHaveText('Dashboard');
  await page.keyboard.press('d');
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.keyboard.press('t');
  await expect(page.getByRole('searchbox', { name: /^Search in/ })).toBeFocused();
  await page.keyboard.type('tax 2026');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/tags__id__all=3$/);
  await expect(documentCount(page)).toHaveText(/with these filters$/);
});

test('letters open the other filters', async ({ page }) => {
  await openList(page);
  for (const [key, name] of [
    ['y', 'Correspondent'],
    ['u', 'Document type'],
    ['i', 'Storage path'],
  ] as const) {
    await page.keyboard.press(key);
    await expect(page.getByRole('dialog', { name: `Filter: \u2068${name}\u2069` })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
  }
});

test('the page and the list are selected with a key, and Escape does one step', async ({ page }) => {
  await openList(page);
  await page.keyboard.press('p');
  await says(page, '50 of 60 selected');
  await page.keyboard.press('a');
  await says(page, '60 of 60 selected');
  await page
    .locator('[data-document]')
    .first()
    .click({ position: { x: 3, y: 12 } });
  await says(page, '59 of 60 selected');
  // An open menu closes first. The key opens the one for the selected documents now.
  await page.keyboard.press('t');
  await expect(page.getByRole('dialog', { name: /^Change for the selected documents/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await says(page, '59 of 60 selected');
  await page.keyboard.press('Escape');
  await says(page, '60 documents with these filters');
  await page.keyboard.press('Escape');
  await expect(page).toHaveURL(/\/documents$/);
});

test('the first selected document opens, on whatever page it is', async ({ page }) => {
  await openList(page);
  const ids = await shownDocuments(page);
  await page.keyboard.press('o');
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[0]}/details$`));
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(`[data-document="${ids[0]}"]`)).toBeFocused();
  await page.locator(`[data-document="${ids[4]}"]`).click({ position: { x: 3, y: 12 } });
  const mod = await modKey(page);
  await page.keyboard.press(`${mod}+ArrowRight`);
  await expect(page).toHaveURL(/page=2$/);
  await expect(page.locator('[data-document]')).toHaveCount(10);
  await page.keyboard.press(`${mod}+ArrowRight`);
  await page.keyboard.press('o');
  await expect(page).toHaveURL(new RegExp(`/documents/${ids[4]}/details$`));
  await page.goBack();
  await expect(page.locator('[data-document]')).toHaveCount(10);
  await page.keyboard.press(`${mod}+ArrowLeft`);
  await expect(page.locator('[data-document]')).toHaveCount(50);
});

test.describe('a dialog that cannot be loaded', () => {
  test.use({
    expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|dynamically imported/],
  });
  test('says so, and opens at the next try', async ({ page }) => {
    await openList(page);
    await page.route('**/keyboard-dialog*.js', (route) => route.abort());
    await page.keyboard.press('?');
    await expect(page.getByText('This dialog could not be loaded.')).toBeVisible();
    await expect(page.getByRole('dialog', { name: 'Keyboard' })).toBeHidden();
    await page.unroute('**/keyboard-dialog*.js');
    await page.keyboard.press('?');
    await expect(page.getByRole('dialog', { name: 'Keyboard' })).toBeVisible();
  });
});

test('a key that stays down does its work once', async ({ page }) => {
  await openList(page);
  await page.keyboard.press('p');
  await says(page, '50 of 60 selected');
  // The first one clears the selection. The next one would remove the filters.
  await page.keyboard.down('Escape');
  await says(page, '60 documents with these filters');
  await page.keyboard.down('Escape');
  await page.keyboard.down('Escape');
  await page.keyboard.up('Escape');
  await expect(page).toHaveURL(/id__in=/);
  await page.keyboard.press('Escape');
  await expect(page).toHaveURL(/\/documents$/);
});

test('a letter that is a part of a composed sign is no key', async ({ page }) => {
  await openList(page);
  const send = (isComposing: boolean) =>
    page.evaluate(
      (state) =>
        document.body.dispatchEvent(
          new KeyboardEvent('keydown', { key: 's', code: 'KeyS', bubbles: true, isComposing: state }),
        ),
      isComposing,
    );
  await send(true);
  // The answer to another key shows that the first one did nothing.
  await page.keyboard.press('p');
  await says(page, '50 of 60 selected');
  await expect(heading(page)).toHaveText('Documents');
  await send(false);
  await expect(heading(page)).toHaveText('Settings');
});

test('a list box that is a part of the page takes letters only when it has the focus', async ({ page }) => {
  await openList(page);
  await page.evaluate(() => {
    const list = document.createElement('div');
    list.role = 'listbox';
    list.ariaLabel = 'Views';
    list.innerHTML = '<div role="option" tabindex="0">Inbox</div>';
    document.querySelector('main')?.append(list);
  });
  await page.keyboard.press('p');
  await says(page, '50 of 60 selected');
  await page.getByRole('option', { name: 'Inbox' }).focus();
  await page.keyboard.press('s');
  await page.keyboard.press('?');
  await expect(heading(page)).toHaveText('Documents');
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await page.waitForTimeout(800);
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard' })).toBeVisible();
});

test('letters in a field are only text', async ({ page }) => {
  await page.goto(sixty);
  await expect(page.locator('[data-document]')).toHaveCount(50);
  const field = page.getByRole('searchbox', { name: 'Title and content' });
  await field.click();
  await page.keyboard.type('add?');
  await expect(field).toHaveValue('add?');
  await expect(heading(page)).toHaveText('Documents');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('[aria-selected="true"]')).toHaveCount(0);
});

test('no key works behind a dialog', async ({ page }) => {
  await page.goto(`documents/${ownDocument(13)}/details`);
  await page.getByRole('button', { name: 'Delete this document' }).click();
  await expect(page.getByRole('alertdialog')).toBeVisible();
  const address = page.url();
  for (const key of ['h', '?', `${await modKey(page)}+ArrowRight`]) await page.keyboard.press(key);
  await expect(page.getByRole('alertdialog')).toBeVisible();
  expect(page.url()).toBe(address);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  expect(page.url()).toBe(address);
  await page.keyboard.press('Escape');
  await expect(page).toHaveURL(/\/documents$/);
});

test('who types on while the next document opens does not leave it', async ({ page }) => {
  const first = ownDocument(0);
  // The numbers up to 99 are all in use. This one has room for five repeated runs.
  const second = first + 10;
  await page.goto(`documents?id__in=${first},${second}`);
  await expect(page.locator('[data-document]')).toHaveCount(2);
  const [open, next] = await shownDocuments(page);
  await page.locator(`[data-document="${open}"]`).getByRole('link').first().click();
  // The next document comes while the user types.
  await page.route(requestsOf(next), async (route) => {
    await new Promise((done) => setTimeout(done, 1000));
    await route.continue();
  });
  await page.getByRole('textbox', { name: 'Title' }).fill('Saved');
  await page.keyboard.press(`${await modKey(page)}+Shift+s`);
  await expect(page.getByText(/^Saved: /)).toBeVisible();
  await page.keyboard.type('and hands do this and that', { delay: 100 });
  await expect(page).toHaveURL(new RegExp(`/documents/${next}/details$`));
  await expect(heading(page)).not.toHaveText('Saved');
  // After a moment, a letter is a key again.
  await page.waitForTimeout(700);
  await page.getByRole('textbox', { name: 'Title' }).blur();
  await page.keyboard.press('d');
  await expect(page).toHaveURL(/\/documents\?id__in=/);
});

test('a document is saved from its field, and the next one opens', async ({ page, request }) => {
  const documents = [19, 99].map(ownDocument);
  for (const id of documents)
    await request.patch(`api/documents/${id}/`, { data: { title: `Before ${id}` } });
  await page.goto(`documents?id__in=${documents}`);
  await expect(page.locator('[data-document]')).toHaveCount(2);
  const [first, second] = await shownDocuments(page);
  await page.locator(`[data-document="${first}"]`).getByRole('link').first().click();
  const title = page.getByRole('textbox', { name: 'Title' });
  const mod = await modKey(page);
  await title.fill('Saved with a key');
  await page.keyboard.press(`${mod}+s`);
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  await expect(heading(page)).toHaveText('Saved with a key');
  await title.fill('Saved on the way');
  await page.keyboard.press(`${mod}+Shift+s`);
  await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
  await expect(title).toHaveValue(`Before ${second}`);
  // In a field, the arrows belong to the cursor.
  await title.focus();
  await page.keyboard.press(`${mod}+ArrowLeft`);
  await page.waitForTimeout(300);
  await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
  await title.blur();
  await page.keyboard.press(`${mod}+ArrowLeft`);
  await expect(page).toHaveURL(new RegExp(`/documents/${first}/details$`));
  await expect(title).toHaveValue('Saved on the way');
  await title.fill('The last step');
  await page.keyboard.press(`${mod}+Shift+s`);
  await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
  await expect(title).toHaveValue(`Before ${second}`);
  await title.fill('Nothing comes next');
  await page.keyboard.press(`${mod}+Shift+s`);
  await expect(page).toHaveURL(/\/documents\?id__in=/);
});

test.describe('the list of keys', () => {
  test('opens and closes with its key, and is different on each page', async ({ page }) => {
    const everywhere = ['H', 'D', 'S', '/', '?'];
    await page.goto('dashboard');
    await expect(heading(page)).toHaveText('Dashboard');
    await page.keyboard.press('?');
    expect(await keysIn(page, 'Everywhere')).toEqual(everywhere);
    expect(await keysIn(page, 'Documents')).toEqual([]);
    await page.keyboard.press('?');
    await expect(page.getByRole('dialog')).toHaveCount(0);

    const ctrl = (await modKey(page)) === 'Meta' ? '⌘' : 'Ctrl';
    await page.keyboard.press('d');
    await expect(page.locator('[data-document]').first()).toBeVisible();
    await page.keyboard.press('?');
    expect(await keysIn(page, 'Documents')).toEqual(
      ['Esc', 'A', 'P', 'O', 'T', 'Y', 'U', 'I'].concat(`${ctrl}+→`, `${ctrl}+←`),
    );
    expect(await keysIn(page, 'Everywhere')).toEqual(everywhere);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);

    await page.keyboard.press('o');
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await page.keyboard.press('?');
    const shift = ctrl === '⌘' ? '⇧' : 'Shift';
    expect((await keysIn(page, 'Document')).sort()).toEqual(
      ['Esc', `${ctrl}+S`, `${ctrl}+${shift}+S`, `${ctrl}+→`, `${ctrl}+←`].sort(),
    );
  });

  test('has only what the user may do', async ({ page }) => {
    await asUser(page, { permissions: ['view_document', 'view_correspondent'] });
    await openList(page);
    await page.keyboard.press('t');
    await page.keyboard.press('s');
    await page.keyboard.press('?');
    await expect(heading(page)).toHaveText('Documents');
    const keys = [...(await keysIn(page, 'Documents')), ...(await keysIn(page, 'Everywhere'))];
    expect(keys).toEqual(expect.arrayContaining(['Y', 'A', 'H', 'D']));
    for (const key of ['T', 'U', 'I', 'S']) expect(keys).not.toContain(key);
  });

  test('can switch off the keys without Ctrl', async ({ page }) => {
    const stored = await asUser(page, { settings: { x_other: 1 } });
    await openList(page);
    await page.getByRole('button', { name: /your account/ }).click();
    await page.getByRole('menuitem', { name: 'Keyboard' }).click();
    const single = page.getByRole('checkbox', { name: 'Use single letters and signs as keys' });
    await single.press('Space');
    await expect(single).not.toBeChecked();
    await expect.poll(() => stored.settings).toEqual({ x_other: 1, depaper: { single_keys: false } });
    expect(await keysIn(page, 'Everywhere')).toEqual([]);
    await page.keyboard.press('?');
    await page.getByRole('dialog').getByRole('button', { name: 'Close' }).click();
    for (const key of ['?', 'p', 'h']) await page.keyboard.press(key);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(heading(page)).toHaveText('Documents');
    await expect(page.locator('[aria-selected="true"]')).toHaveCount(0);
    // Esc is no letter.
    await page.keyboard.press('Escape');
    await expect(page).toHaveURL(/\/documents$/);
  });
});

test.describe('from right to left', () => {
  test.use({ locale: 'ar-XB' });

  test('the arrows lead in the direction of reading', async ({ page, browserName }) => {
    test.skip(browserName !== 'chromium', 'Only this browser takes the test language');
    await showAs(page, 'table');
    await openList(page);
    await page.keyboard.press('Control+ArrowLeft');
    await expect(page).toHaveURL(/page=2$/);
    await expect(page.locator('[data-document]')).toHaveCount(10);
    await page.keyboard.press('Control+ArrowRight');
    await expect(page.locator('[data-document]')).toHaveCount(50);
  });
});

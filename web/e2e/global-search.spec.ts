import { expect, modKey, ownArchive, test } from './test.ts';

const empty = {
  total: 0,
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
  workflows: [],
};

test('the top search waits for three letters and opens a result by keyboard', async ({ page }) => {
  const requests: string[] = [];
  await page.route(/\/api\/search\/\?/, async (route) => {
    requests.push(new URL(route.request().url()).searchParams.get('query') ?? '');
    await route.fulfill({
      json: { ...empty, total: 1, documents: [{ id: 12, title: 'Water bill', created: '2021-11-12' }] },
    });
  });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard', level: 1 })).toBeVisible();
  await page.keyboard.press('/');
  const field = page.getByRole('searchbox', { name: 'Search the archive' });
  await expect(field).toBeFocused();
  await field.fill('Wa');
  await expect(page.getByRole('link', { name: /Water bill/ })).toHaveCount(0);
  await field.fill('Water');
  const result = page.getByRole('link', { name: /^Water bill/ });
  await expect(result).toBeVisible();
  expect(requests).toEqual(['Water']);
  await field.press('ArrowDown');
  await expect(result).toBeFocused();
  await result.press('ArrowRight');
  await expect(page.getByRole('link', { name: /Download.*Water bill/ })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(field).toBeFocused();
  const popup = page.waitForEvent('popup');
  await field.press(`${await modKey(page)}+Enter`);
  const tab = await popup;
  await expect(tab).toHaveURL(/\/paperless\/documents\/12\/details$/);
  await tab.close();
  await expect(page).toHaveURL(/\/dashboard$/);
  await field.press('Enter');
  await expect(page).toHaveURL(/\/paperless\/documents\/12\/details$/);
});

test.describe('without the script for its results', () => {
  test.use({ expectedMessages: [/404|Failed to fetch|Load failed|error loading|Importing a module/] });

  test('a direct link to an editor shows the failure and lets the user try again', async ({ page }) => {
    await ownArchive(page);
    await page.route('**/search-list*.js*', (route) => route.fulfill({ status: 404 }));
    await page.goto('dashboard?edit-search-result=groups:1');
    const again = page.getByRole('search').getByRole('button', { name: 'Try again' });
    await expect(again).toBeInViewport();
    await page.unroute('**/search-list*.js*');
    await again.click();
    await expect(page.getByRole('dialog', { name: 'Change the group' })).toBeVisible();
  });

  test('the top search says so, tries again, and still opens the list of the documents', async ({ page }) => {
    await page.route(/\/api\/search\/\?/, (route) =>
      route.fulfill({
        json: { ...empty, total: 1, documents: [{ id: 12, title: 'Water bill', created: '2021-11-12' }] },
      }),
    );
    await page.route('**/search-list*.js*', (route) => route.fulfill({ status: 404 }));
    await page.goto('dashboard');
    const field = page.getByRole('searchbox', { name: 'Search the archive' });
    await field.fill('Water');
    const again = page.getByRole('search').getByRole('button', { name: 'Try again' });
    await expect(again).toBeVisible();
    await page.unroute('**/search-list*.js*');
    await again.click();
    await expect(page.getByRole('link', { name: /^Water bill/ })).toBeVisible();
    await field.fill('Water works');
    await field.press('Enter');
    await expect(page).toHaveURL(/\/documents\?text=Water\+works$/);
  });
});

test('Escape in the editor of a result closes only the editor', async ({ page }) => {
  await ownArchive(page);
  await page.route(/\/api\/search\/\?/, async (route) => {
    const group = await (await page.request.get('api/groups/1/')).json();
    await route.fulfill({ json: { ...empty, total: 1, groups: [group] } });
  });
  await page.goto('dashboard');
  const field = page.getByRole('searchbox', { name: 'Search the archive' });
  await field.fill('Acc');
  const result = page.getByRole('link', { name: /^Edit.*Accounting/ });
  await result.click();
  const dialog = page.getByRole('dialog', { name: 'Change the group' });
  await expect(dialog.getByRole('textbox', { name: 'Name', exact: true })).toHaveValue('Accounting');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(result).toBeFocused();
  await expect(field).toHaveValue('Acc');
  await page.keyboard.press('Escape');
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('');
});

test('picking a suggested word leaves the document list alone until Enter', async ({ page }) => {
  await page.route('**/api/search/autocomplete/?term=tun', (route) => route.fulfill({ json: ['tuning'] }));
  await page.goto('documents');
  await page.getByRole('button', { name: /^Search in:/ }).click();
  await page.getByRole('menuitemradio', { name: 'Full text' }).click();
  const field = page.getByRole('combobox', { name: 'Full text' });
  await field.fill('piano tun');
  await expect(page.getByRole('option', { name: 'tuning' })).toBeVisible();
  await field.press('ArrowDown');
  await field.press('Enter');
  await expect(field).toHaveValue('piano tuning');
  await expect(page).toHaveURL(/\/documents$/);
  await field.press('Enter');
  await expect(page).toHaveURL(/\?query=piano[+%20]+tuning$/);
});

test('a group result opens the group editor and saves without leaving the dashboard', async ({ page }) => {
  await ownArchive(page);
  await page.route(/\/api\/search\/\?/, async (route) => {
    const group = await (await page.request.get('api/groups/1/')).json();
    await route.fulfill({ json: { ...empty, total: 1, groups: [group] } });
  });
  await page.goto('dashboard');
  await page.getByRole('searchbox', { name: 'Search the archive' }).fill('Acc');
  await page.getByRole('link', { name: /^Edit.*Accounting/ }).click();
  const dialog = page.getByRole('dialog', { name: 'Change the group' });
  const name = dialog.getByRole('textbox', { name: 'Name', exact: true });
  await expect(name).toHaveValue('Accounting');
  await expect(dialog.getByRole('checkbox', { name: /Documents.*View/ })).toBeVisible();
  await name.fill('Accounting team');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole('link', { name: /Edit.*Accounting team/ })).toBeVisible();
  await expect(page).toHaveURL(/\/dashboard$/);
});

test('at phone width, scrolling the list hides and reveals the search row', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('documents');
  const field = page.getByRole('searchbox', { name: 'Search the archive' });
  await expect(field).toBeVisible();
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.mouse.move(160, 400);
  await page.mouse.wheel(0, 400);
  await expect(field).toBeHidden();
  await page.mouse.wheel(0, -180);
  await expect(field).toBeVisible();
  await page.mouse.wheel(0, 240);
  await expect(field).toBeHidden();
  await page.locator('main').focus();
  await page.keyboard.press('/');
  await expect(field).toBeFocused();
});

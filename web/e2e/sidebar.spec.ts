import type { Page } from '@playwright/test';
import { asUser, expect, ownArchive, test } from './test.ts';

/** What the user can change in the navigation (#148). */

const navigation = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Arrange the navigation' });
const opener = (page: Page) => page.getByRole('button', { name: 'Arrange the navigation' });
const entry = (page: Page, name: string) => dialog(page).getByRole('checkbox', { name, exact: true });
const link = (page: Page, name: string) => navigation(page).getByRole('link', { name });
const rows = (page: Page) => page.getByRole('grid', { name: 'Order of the saved views' }).getByRole('row');
const preferences = async (page: Page) =>
  (await (await page.request.get('api/ui_settings/')).json()).settings;
const store = (page: Page, settings: object) => page.request.post('api/ui_settings/', { data: { settings } });

async function createViews(page: Page, ...names: string[]): Promise<number[]> {
  const ids: number[] = [];
  for (const name of names) {
    const answer = await page.request.post('api/saved_views/', { data: { name, filter_rules: [] } });
    ids.push((await answer.json()).id);
  }
  return ids;
}

test.beforeEach(({ page }) => ownArchive(page));

test('an entry goes away and comes back at once, and its page still opens', async ({ page }) => {
  await store(page, { sidebar: { hidden_items: ['workflows', 'something_new'] }, x_other: 1 });
  await page.goto('dashboard');
  await opener(page).click();
  await expect(entry(page, 'Workflows')).not.toBeChecked();
  await expect(entry(page, 'Mail')).toBeChecked();
  await dialog(page).getByText('Mail', { exact: true }).click();
  await expect(entry(page, 'Mail')).not.toBeChecked();
  await dialog(page).getByText('Workflows', { exact: true }).click();
  // The dialog hides the page from screen readers, and the eye sees the change behind it.
  await expect(page.locator('nav a').filter({ hasText: /^Mail/ })).toHaveCount(0);
  await expect(page.locator('nav a').filter({ hasText: /^Workflows/ })).toBeVisible();
  await dialog(page).getByRole('button', { name: 'Close' }).click();
  await expect(opener(page)).toBeFocused();
  // Another program can know more names.
  await expect
    .poll(() => preferences(page))
    .toMatchObject({ sidebar: { hidden_items: ['mail', 'something_new'] }, x_other: 1 });
  await page.reload();
  await expect(link(page, 'Workflows')).toBeVisible();
  await expect(link(page, 'Mail')).toHaveCount(0);
  await page.goto('mail');
  await expect(page.getByRole('heading', { name: 'Mail', level: 1 })).toBeVisible();
});

test('views get another place with the buttons and by dragging', async ({ page }) => {
  const names = ['Bills', 'Rent', 'Taxes', 'Hidden'];
  const [bills = 0, rent = 0, taxes = 0, hidden = 0] = await createViews(page, ...names);
  const gone = 987_654;
  await store(page, {
    saved_views: {
      sidebar_views_visible_ids: [bills, rent, taxes, gone],
      sidebar_views_sort_order: [gone, hidden],
    },
  });
  await page.goto('dashboard');
  // Without the numbers behind the names.
  const links = navigation(page)
    .getByRole('link', { name: /Bills|Rent|Taxes/ })
    .locator('[dir=auto]');
  await expect(links).toHaveText(['Bills', 'Rent', 'Taxes']);
  await opener(page).click();
  await expect(rows(page)).toHaveText([/Bills/, /Rent/, /Taxes/]);
  await dialog(page)
    .getByRole('button', { name: /^Move \W*Taxes\W* up$/ })
    .click();
  await expect(rows(page)).toHaveText([/Bills/, /Taxes/, /Rent/]);
  const order = async () => (await preferences(page)).saved_views.sidebar_views_sort_order;
  // A view that is not in the sidebar keeps its place behind the others.
  await expect.poll(order).toEqual([bills, taxes, rent, gone, hidden]);

  const [from, to] = [await rows(page).nth(2).boundingBox(), await rows(page).first().boundingBox()];
  if (!from || !to) throw new Error('The rows are not there');
  await page.mouse.move(from.x + 12, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + 40, to.y + to.height / 2, { steps: 10 });
  await expect(async () => {
    await page.mouse.move(to.x + 40, to.y + 4, { steps: 3 });
    await expect(dialog(page).locator('[data-drop-target]').first()).toBeAttached({ timeout: 200 });
  }).toPass();
  await page.mouse.up();
  await expect(rows(page)).toHaveText([/Rent/, /Bills/, /Taxes/]);
  await expect.poll(order).toEqual([rent, bills, taxes, gone, hidden]);
  await page.reload();
  await expect(links).toHaveText(['Rent', 'Bills', 'Taxes']);
});

test('the narrow form has the button too, and the names come with the focus', async ({ page }) => {
  await store(page, { slim_sidebar: true });
  await page.goto('dashboard');
  await expect(navigation(page).getByText('Version')).toHaveCount(0);
  await opener(page).focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('tooltip', { name: 'Arrange the navigation' })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(dialog(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(opener(page)).toBeFocused();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Show the names of the pages' })).toBeVisible();
});

test('the version of Depaper stands below the entries', async ({ page }) => {
  await page.goto('dashboard');
  await expect(navigation(page).getByText(/^Version \W*0\.1\.0\W*$/)).toBeVisible();
});

test('who has no saved preferences has no button for them', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  await page.goto('dashboard');
  await expect(page.getByRole('button', { name: 'Show only the icons' })).toBeVisible();
  await expect(opener(page)).toHaveCount(0);
});

test('only entries with the right are there, and no list without two views', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'add_uisettings', 'view_document'] });
  await page.goto('dashboard');
  await expect(link(page, 'Documentation')).toBeVisible();
  await expect(navigation(page).getByRole('heading')).toHaveCount(0);
  await opener(page).click();
  await expect(dialog(page).getByRole('checkbox')).toHaveCount(2);
  await expect(entry(page, 'Dashboard')).toBeChecked();
  await expect(entry(page, 'Documentation')).toBeChecked();
  await expect(rows(page)).toHaveCount(0);
});

test.describe('a server that refuses the change', () => {
  test.use({ expectedMessages: [/status of 500/] });

  test('gets a message, and the next start shows what the server has', async ({ page }) => {
    await page.goto('dashboard');
    await page.route('**/api/ui_settings/', (route) =>
      route.request().method() === 'POST' ? route.fulfill({ status: 500 }) : route.continue(),
    );
    await opener(page).click();
    await dialog(page).getByText('Mail', { exact: true }).click();
    await expect(page.getByText(/^Your choice could not be saved/).first()).toBeVisible();
    await page.unroute('**/api/ui_settings/');
    await page.reload();
    await expect(link(page, 'Mail')).toBeVisible();
  });
});

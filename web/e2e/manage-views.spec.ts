import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, test } from './test.ts';

type View = components['schemas']['SavedView'];

/** Each archive begins with this view, which has the ID 1 and belongs to nobody. */
const first = 'Papers of the house';

const card = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const nameIn = (place: Locator) => place.getByRole('textbox', { name: 'Name' });
const box = (place: Locator, where: 'in the sidebar' | 'on the dashboard') =>
  place.getByRole('checkbox', { name: `Show it ${where}` });
const button = (place: Locator | Page, name: string) => place.getByRole('button', { name, exact: true });
const save = (page: Page) => button(page, 'Save');
const saved = (page: Page) => page.getByText('Saved.', { exact: true });
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
const leaving = (page: Page) => page.getByRole('alertdialog', { name: 'Leave without saving?' });
const group = (place: Locator, name: 'Shown' | 'Hidden') => place.getByRole('listbox', { name });

async function create(page: Page, name: string, data: object = {}): Promise<number> {
  const answer = await page.request.post('api/saved_views/', { data: { name, filter_rules: [], ...data } });
  expect(answer.status()).toBe(201);
  return (await answer.json()).id;
}
const stored = async (page: Page, id: number): Promise<View> =>
  (await page.request.get(`api/saved_views/${id}/?full_perms=true`)).json();
const places = async (page: Page) =>
  (await (await page.request.get('api/ui_settings/')).json()).settings.saved_views;
const show = (page: Page, saved_views: object) =>
  page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });

/** The requests that can change the views or their places, in order. */
function changes(page: Page): { method: string; path: string; body: unknown }[] {
  const sent: ReturnType<typeof changes> = [];
  page.on('request', (request) => {
    const method = request.method();
    const path = new URL(request.url()).pathname.split('/api/')[1] ?? '';
    // The navigation also posts counts and the first visit. Neither can change a view.
    if (method !== 'GET' && path !== 'documents/counts/' && path !== 'ui_settings/first_visit/')
      sent.push({ method, path, body: request.postDataJSON() });
  });
  return sent;
}

test.beforeEach(({ page }) => ownArchive(page));

test('a switch changes only the place of a view, and a new name only the name', async ({ page }) => {
  const [bills, taxes] = [await create(page, 'Bills'), await create(page, 'Taxes')];
  await show(page, { sidebar_views_visible_ids: [taxes] });
  await page.goto('savedviews');
  await expect(page.getByRole('main').getByRole('heading', { level: 2 })).toHaveText([
    'Bills',
    first,
    'Taxes',
  ]);
  await expect(save(page)).toBeDisabled();
  const sent = changes(page);
  await box(card(page, 'Bills'), 'on the dashboard').press('Space');
  await expect(page.getByText('The places of the views are changed.')).toBeVisible();
  expect(sent).toEqual([]);
  await save(page).click();
  await expect(saved(page)).toBeVisible();
  expect(sent.map(({ method, path }) => `${method} ${path}`)).toEqual(['POST ui_settings/']);
  expect(await places(page)).toMatchObject({ dashboard_views_visible_ids: [bills] });

  await nameIn(card(page, 'Taxes')).fill('Taxes and fees');
  await expect(page.getByText(/^\W*1\W* view is changed\./)).toBeVisible();
  await save(page).click();
  await expect(saved(page)).toBeVisible();
  expect(sent.slice(1)).toEqual([
    { method: 'PATCH', path: `saved_views/${taxes}/`, body: { name: 'Taxes and fees' } },
  ]);
  await expect(sidebar(page).getByRole('link', { name: 'Taxes and fees' })).toBeVisible();
  await expect(card(page, 'Taxes and fees')).toBeVisible();
  await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
  await expect(page.getByRole('main').getByRole('link', { name: 'Bills' })).toBeVisible();
});

test('fields go to the other group with the keyboard and with the mouse', async ({ page }) => {
  const id = await create(page, 'Taxes', { display_mode: 'table', display_fields: ['title', 'created'] });
  await page.goto('savedviews');
  const taxes = card(page, 'Taxes');
  await expect(group(taxes, 'Shown').getByRole('option')).toHaveText(['Title', 'Date']);
  await group(taxes, 'Hidden').getByRole('option', { name: 'Pages' }).focus();
  await page.keyboard.press('Enter');
  // The keyboard goes on from the neighbor.
  await expect(group(taxes, 'Hidden').getByRole('option').and(page.locator(':focus'))).toHaveCount(1);
  await expect(taxes.getByRole('status')).toHaveText(/Pages\W* is shown now/);
  // A click in the middle of a field once began to drag it.
  await group(taxes, 'Shown').getByRole('option', { name: 'Date' }).click();
  await expect(group(taxes, 'Hidden').getByRole('option', { name: 'Date' })).toBeVisible();
  // The names of the custom fields are there too.
  const [from, to] = [
    await group(taxes, 'Hidden').getByRole('option', { name: 'Owner' }).boundingBox(),
    await group(taxes, 'Shown').boundingBox(),
  ];
  if (!from || !to) throw new Error('The groups are not there');
  await page.mouse.move(from.x + 8, from.y + 8);
  await page.mouse.down();
  await page.mouse.move(to.x + to.width - 20, to.y + to.height / 2, { steps: 10 });
  await expect(async () => {
    await page.mouse.move(to.x + to.width - 24, to.y + to.height / 2, { steps: 3 });
    await expect(group(taxes, 'Shown')).toHaveAttribute('data-drop-target', 'true', { timeout: 200 });
  }).toPass();
  await page.mouse.up();
  await expect(group(taxes, 'Shown').getByRole('option')).toHaveText(['Title', 'Pages', 'Owner']);
  // After a drag, WebKit on Linux does not report the next press of the pointer. So the first click is no use.
  await taxes.getByText('Visible fields').click();
  await save(page).click();
  await expect(saved(page)).toBeVisible();
  expect((await stored(page, id)).display_fields?.toSorted()).toEqual(['owner', 'pagecount', 'title']);
  await taxes.getByRole('link', { name: 'Taxes' }).click();
  await expect(page.getByRole('columnheader', { name: 'Pages' })).toBeVisible();
  await expect(page.getByRole('columnheader', { name: 'Date' })).toHaveCount(0);
});

test('a picture, a form and a number are stored', async ({ page }) => {
  await show(page, { sidebar_views_visible_ids: [1] });
  await page.goto('savedviews');
  const house = card(page, first);
  await house.getByText(/^Picture: \W*House/).click();
  await house.getByRole('option', { name: 'Receipt' }).click();
  await house.getByRole('button', { name: /Form of the list/ }).click();
  await page.getByRole('option', { name: 'Large cards' }).click();
  await house.getByRole('textbox', { name: 'Documents on the dashboard' }).fill('5');
  await save(page).click();
  await expect(saved(page)).toBeVisible();
  expect(await stored(page, 1)).toMatchObject({ icon: 'receipt', display_mode: 'largeCards', page_size: 5 });
});

test('the order in the sidebar waits for "Save" too', async ({ page }) => {
  const [bills, taxes] = [await create(page, 'Bills'), await create(page, 'Taxes')];
  await show(page, { sidebar_views_visible_ids: [1, bills] });
  await page.goto('savedviews');
  // Without the numbers behind the names.
  const links = sidebar(page)
    .getByRole('link', { name: /Bills|Papers|Taxes/ })
    .locator('[dir=auto]');
  await expect(links).toHaveText(['Bills', first]);
  const rows = page.getByRole('grid', { name: 'Order in the sidebar' }).getByRole('row');
  await expect(rows).toHaveText([/Bills/, /Papers/]);
  // A switch that is not saved yet counts here already.
  await box(card(page, 'Taxes'), 'in the sidebar').press('Space');
  await expect(rows).toHaveText([/Bills/, /Papers/, /Taxes/]);
  await button(page, 'Move \u2068Taxes\u2069 up').click();
  await button(page, 'Move \u2068Taxes\u2069 up').click();
  await expect(rows).toHaveText([/Taxes/, /Bills/, /Papers/]);
  await expect(links).toHaveText(['Bills', first]);
  await save(page).click();
  await expect(links).toHaveText(['Taxes', 'Bills', first]);
  // The sidebar does not wait for the answer of the server.
  await expect(saved(page)).toBeVisible();
  expect(await places(page)).toMatchObject({ sidebar_views_sort_order: [taxes, bills, 1] });
});

test('changes on another page of the list wait too, and nobody loses them without a question', async ({
  page,
}) => {
  for (let count = 10; count < 40; count += 1) await create(page, `View ${count}`);
  await page.goto('savedviews');
  await expect(page.getByRole('main').getByRole('heading', { level: 2 })).toHaveCount(25);
  await nameIn(card(page, first)).fill('Our house');
  await page.getByRole('button', { name: 'Next page' }).click();
  await expect(leaving(page)).toHaveCount(0);
  await expect(card(page, 'View 39')).toBeVisible();
  await expect(page.getByText(/^\W*1\W* view is changed\./)).toBeVisible();
  await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
  await button(leaving(page), 'Stay here').click();
  await nameIn(card(page, 'View 39')).fill('The last one');
  await save(page).click();
  await expect(saved(page)).toBeVisible();
  expect((await stored(page, 1)).name).toBe('Our house');
  await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
  await expect(leaving(page)).toHaveCount(0);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dashboard');
});

test('"Discard changes" brings everything back', async ({ page }) => {
  await page.goto('savedviews');
  const house = card(page, first);
  await nameIn(house).fill('Our house');
  await box(house, 'in the sidebar').press('Space');
  await expect(house.getByText('Changed', { exact: true })).toBeVisible();
  await button(page, 'Discard changes').click();
  await expect(nameIn(house)).toHaveValue(first);
  await expect(box(house, 'in the sidebar')).not.toBeChecked();
  await expect(save(page)).toBeDisabled();
});

test.describe('in a low window, such as a phone on its side', () => {
  test.use({ viewport: { width: 844, height: 390 } });

  test('"Save" is below the content, and nothing lies over it', async ({ page }) => {
    const bills = await create(page, 'Bills');
    await create(page, 'Taxes');
    await page.goto('savedviews');
    await box(card(page, 'Bills'), 'in the sidebar').press('Space');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(await places(page)).toMatchObject({ sidebar_views_visible_ids: [bills] });
    await page.goto('settings/general');
    await page.getByRole('checkbox', { name: 'Show only the icons' }).press('Space');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
  });
});

test.describe('a place that another device has changed', () => {
  test('stays, on the page with all views', async ({ page }) => {
    const [bills, taxes, rent] = [
      await create(page, 'Bills'),
      await create(page, 'Taxes'),
      await create(page, 'Rent'),
    ];
    await show(page, { sidebar_views_visible_ids: [1], dashboard_views_visible_ids: [1, rent] });
    await page.goto('savedviews');
    await expect(card(page, 'Taxes')).toBeVisible();
    // The page does not hear of this.
    await show(page, { sidebar_views_visible_ids: [1, bills], dashboard_views_visible_ids: [1, taxes] });
    await box(card(page, 'Rent'), 'in the sidebar').press('Space');
    await box(card(page, 'Bills'), 'on the dashboard').press('Space');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    const now = await places(page);
    expect(now.sidebar_views_visible_ids.toSorted()).toEqual([1, bills, rent].toSorted());
    expect(now.dashboard_views_visible_ids.toSorted()).toEqual([1, bills, taxes].toSorted());
    await expect(box(card(page, 'Bills'), 'in the sidebar')).toBeChecked();
    await expect(box(card(page, 'Rent'), 'on the dashboard')).not.toBeChecked();
  });

  test('stays, when the list becomes a new view', async ({ page }) => {
    const bills = await create(page, 'Bills');
    await page.goto('documents');
    await expect(page.locator('[data-document]').first()).toBeVisible();
    // The page reads the preferences right before it creates the view, and this comes a moment later.
    await page.route('**/api/saved_views/', async (route) => {
      if (route.request().method() === 'POST') await show(page, { sidebar_views_visible_ids: [bills] });
      await route.continue();
    });
    await page.getByRole('button', { name: 'Views' }).click();
    await page.getByRole('menuitem', { name: /^Save as a new view/ }).click();
    const dialog = page.getByRole('dialog', { name: 'Save the list as a view' });
    await nameIn(dialog).fill('Taxes');
    await dialog.getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
    await button(dialog, 'Save').click();
    await expect(sidebar(page).getByRole('link', { name: 'Taxes' })).toBeVisible();
    await expect(sidebar(page).getByRole('link', { name: 'Bills' })).toBeVisible();
    const now = await places(page);
    expect(now.sidebar_views_visible_ids.toSorted()).toEqual([bills, bills + 1]);
  });
});

test.describe('places that the server refuses', () => {
  test.use({ expectedMessages: [/status of 500/] });

  test('are gone with "Discard changes", and the next save does not have them', async ({ page }) => {
    const [bills, taxes] = [await create(page, 'Bills'), await create(page, 'Taxes')];
    await page.goto('savedviews');
    await page.route('**/api/ui_settings/', (route) =>
      route.request().method() === 'POST' ? route.fulfill({ status: 500, json: {} }) : route.continue(),
    );
    await box(card(page, 'Bills'), 'in the sidebar').press('Space');
    await save(page).click();
    await expect(page.getByText('Depaper could not save where the views appear.')).toBeVisible();
    await expect(box(card(page, 'Bills'), 'in the sidebar')).toBeChecked();
    await expect(sidebar(page).getByRole('link', { name: 'Bills' })).toHaveCount(0);
    await button(page, 'Discard changes').click();
    await expect(box(card(page, 'Bills'), 'in the sidebar')).not.toBeChecked();
    await page.unroute('**/api/ui_settings/');
    await box(card(page, 'Taxes'), 'in the sidebar').press('Space');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(await places(page)).toMatchObject({ sidebar_views_visible_ids: [taxes] });
    expect(bills).not.toBe(taxes);
  });
});

test.describe('a view that cannot be saved', () => {
  test.use({ expectedMessages: [/status of 400|Failed to load|Load failed|NetworkError|access control/] });

  test('does not stop the others, and the page leads to it', async ({ page }) => {
    for (let count = 10; count < 40; count += 1) await create(page, `View ${count}`);
    await page.goto('savedviews');
    await nameIn(card(page, 'View 10')).fill('View 11');
    await nameIn(card(page, 'View 12')).fill('Another view');
    await page.getByRole('button', { name: 'Next page' }).click();
    await expect(card(page, 'View 39')).toBeVisible();
    await save(page).click();
    await expect(
      page.getByText(/^Not saved: \W*View 10\W*\. The reason stands at the view\.$/),
    ).toBeVisible();
    await expect(page.getByText(/^\W*1\W* view is changed\./)).toBeVisible();
    await button(page, 'Show the view').click();
    // The page changes back to the first one for it.
    await expect(card(page, 'View 10')).toBeFocused({ timeout: 30_000 });
    await expect(card(page, 'View 10')).toContainText('An object with this name');
    await expect(nameIn(card(page, 'View 10'))).toHaveValue('View 11');
    await expect(card(page, 'Another view')).toBeVisible();
  });

  test('because of somebody else is a question to the user', async ({ page }) => {
    const id = await create(page, 'Bills');
    await page.goto('savedviews');
    const bills = card(page, 'Bills');
    await nameIn(bills).fill('My bills');
    // Another field comes along without a word, and the same one is a question.
    await page.request.patch(`api/saved_views/${id}/`, { data: { page_size: 7 } });
    await page.request.patch(`api/saved_views/${id}/`, { data: { name: 'Our bills' } });
    await save(page).click();
    const theirs = card(page, 'Our bills');
    await expect(theirs).toContainText(/Name\W*: \W*Our bills/);
    expect((await stored(page, id)).name).toBe('Our bills');
    await button(theirs, 'Keep my entry').click();
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(await stored(page, id)).toMatchObject({ name: 'My bills', page_size: 7 });
  });

  test('without an answer keeps its entry, and is done when the server has it', async ({ page }) => {
    const id = await create(page, 'Bills');
    await page.goto('savedviews');
    await nameIn(card(page, 'Bills')).fill('My bills');
    let isLost = false;
    await page.route(`**/api/saved_views/${id}/`, async (route) => {
      if (route.request().method() === 'PATCH') {
        await route.fetch();
        isLost = true;
        return route.abort();
      }
      return isLost ? route.abort() : route.continue();
    });
    const lost = page.waitForEvent('requestfailed', (request) => request.method() === 'PATCH');
    await save(page).click();
    await lost;
    await expect(card(page, 'My bills').or(card(page, 'Bills'))).toBeVisible();
    await page.unroute(`**/api/saved_views/${id}/`);
    await expect(async () => {
      if (await save(page).isEnabled()) await save(page).click();
      await expect(save(page)).toBeDisabled({ timeout: 1000 });
    }).toPass();
    expect((await stored(page, id)).name).toBe('My bills');
    await expect(card(page, 'My bills')).toBeVisible();
  });
});

test.describe('a view of somebody else', () => {
  const permissions = ['view_document', 'view_savedview', 'change_savedview', 'delete_savedview'];
  const settings = ['view_uisettings', 'change_uisettings', 'add_uisettings'];

  // A second session, in the same archive, with the rights of the owner.
  const ownerChanges = async (page: Page, id: number, data: object) => {
    const archive = (await page.context().cookies()).find(({ name }) => name === 'test_archive');
    const headers = {
      cookie: `test_archive=${archive?.value}; test_rights=2.view_savedview.change_savedview`,
    };
    expect((await page.request.patch(`api/saved_views/${id}/`, { data, headers })).ok()).toBe(true);
  };

  const access = (view: number[], change: number[]) => ({
    view: { users: view, groups: [] },
    change: { users: change, groups: [] },
  });

  test('says that a view is gone even after only its place changed', async ({ page }) => {
    const id = await create(page, 'Bills', { owner: 2, set_permissions: access([1], []) });
    const account = await asUser(page, { permissions: [...permissions, ...settings] });
    await page.goto('savedviews');
    await box(card(page, 'Bills'), 'on the dashboard').press('Space');
    const data = { set_permissions: access([], []) };
    await ownerChanges(page, id, data);
    await save(page).click();
    await expect(page.getByText(/Bills.*does not exist any more/)).toBeVisible();
    await expect(saved(page)).toHaveCount(0);
    expect(account.writes).toBe(0);
  });

  test('can discard one draft after losing the right to change it', async ({ page }) => {
    const id = await create(page, 'Bills', { owner: 2, set_permissions: access([1], [1]) });
    await asUser(page, { permissions: [...permissions, ...settings] });
    await page.goto('savedviews');
    const bills = card(page, 'Bills');
    await nameIn(bills).fill('My bills');
    const data = { set_permissions: access([1], []) };
    await ownerChanges(page, id, data);
    await save(page).click();
    await expect(bills).toContainText('You may not change this view.');
    await box(card(page, first), 'on the dashboard').press('Space');
    await button(bills, 'Discard changes').click();
    await expect(nameIn(bills)).toHaveValue('Bills');
    await expect(box(card(page, first), 'on the dashboard')).toBeChecked();
  });

  test('asks before mixing the usual fields with another choice', async ({ page }) => {
    const id = await create(page, 'Bills', {
      owner: 2,
      set_permissions: access([1], [1]),
      display_mode: 'table',
      display_fields: ['title', 'created'],
    });
    await asUser(page, { permissions: [...permissions, ...settings] });
    await page.goto('savedviews');
    const bills = card(page, 'Bills');
    for (const name of ['Date', 'Title']) await group(bills, 'Shown').getByRole('option', { name }).click();
    const data = { display_fields: ['title', 'created', 'owner'] };
    await ownerChanges(page, id, data);
    await save(page).click();
    await expect(bills).toContainText(/Visible fields.*Owner/);
    expect((await stored(page, id)).display_fields).toEqual(data.display_fields);
    await button(bills, 'Keep my entry').click();
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect((await stored(page, id)).display_fields).toBeNull();
  });

  test('has fixed fields, and only its places can change', async ({ page }) => {
    const shared = { view: { users: [1], groups: [] }, change: { users: [], groups: [] } };
    const id = await create(page, 'Bills', { owner: 2, set_permissions: shared });
    await asUser(page, { permissions: [...permissions, ...settings] });
    await page.goto('savedviews');
    const bills = card(page, 'Bills');
    await expect(bills).toContainText('You may not change this view.');
    await expect(nameIn(bills)).toHaveAttribute('readonly');
    await expect(bills.getByRole('textbox', { name: 'Documents on the dashboard' })).toHaveAttribute(
      'readonly',
    );
    await expect(group(bills, 'Hidden')).toHaveCount(0);
    await expect(bills.getByRole('button', { name: /^(Delete|Owner)/ })).toHaveCount(0);
    const sent = changes(page);
    await box(bills, 'in the sidebar').press('Space');
    await save(page).click();
    await expect(sidebar(page).getByRole('link', { name: 'Bills' })).toBeVisible();
    // The sidebar shows it before the server has answered.
    await expect(saved(page)).toBeVisible();
    expect(sent.map(({ path }) => path)).toEqual(['ui_settings/']);
    expect(await stored(page, id)).toMatchObject({ name: 'Bills', owner: 2 });
  });
});

test.describe('the access and the deletion', () => {
  const question = (page: Page) => page.getByRole('alertdialog', { name: 'Delete this view?' });

  test('the question names who loses the view, and no gap stays behind', async ({ page }) => {
    const shared = { view: { users: [2, 99], groups: [2] }, change: { users: [], groups: [] } };
    const id = await create(page, 'Bills', { set_permissions: shared });
    await show(page, { sidebar_views_visible_ids: [id, 1], dashboard_views_visible_ids: [id, 1] });
    await page.goto('savedviews');
    await button(card(page, 'Bills'), 'Delete the view \u2068Bills\u2069').click();
    await expect(question(page)).toContainText(/They lose it too: \W*bert, Family\W* and \W*1\W* more/);
    await expect(question(page)).toContainText('Its documents stay.');
    await button(question(page), 'Delete').click();
    await expect(card(page, 'Bills')).toHaveCount(0);
    await expect(sidebar(page).getByRole('link', { name: 'Bills' })).toHaveCount(0);
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await expect(page.locator('section[data-view]').getByRole('heading')).toHaveText([first]);
  });

  test('of a view with changes says nothing about lost changes, and a double click deletes once', async ({
    page,
  }) => {
    const [bills, taxes] = [await create(page, 'Bills'), await create(page, 'Taxes')];
    await show(page, { sidebar_views_visible_ids: [1, bills, taxes] });
    await page.goto('savedviews');
    await nameIn(card(page, 'Taxes')).fill('Fees');
    await button(page, 'Move \u2068Taxes\u2069 up').click();
    await expect(save(page)).toBeEnabled();
    const sent = changes(page);
    await button(card(page, 'Taxes'), 'Delete the view \u2068Taxes\u2069').click();
    await button(question(page), 'Delete').dblclick();
    await expect(page.getByText(/^Deleted: the view \W*Taxes/)).toHaveCount(1);
    await expect(card(page, 'Taxes')).toHaveCount(0);
    expect(sent.map(({ method, path }) => `${method} ${path}`)).toEqual([`DELETE saved_views/${taxes}/`]);
    await expect(page.getByText('does not exist any more')).toHaveCount(0);
    await expect(page.getByText('The places of the views are changed.')).toHaveCount(0);
    await expect(save(page)).toBeDisabled();
  });

  test('the question waits for the newest names each time', async ({ page }) => {
    const id = await create(page, 'Bills');
    const shareWith = (users: number[]) =>
      page.request.patch(`api/saved_views/${id}/`, {
        data: { set_permissions: { view: { users, groups: [] }, change: { users: [], groups: [] } } },
      });
    await shareWith([2]);
    await page.goto('savedviews');
    const ask = () => button(card(page, 'Bills'), 'Delete the view \u2068Bills\u2069').click();
    await ask();
    await expect(question(page)).toContainText(/They lose it too: \W*bert/);
    await button(question(page), 'Cancel').click();
    await expect(question(page)).toHaveCount(0);
    await shareWith([3]);
    let answer = () => {};
    const isFree = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await page.route(`**/api/saved_views/${id}/?full_perms=true`, async (route) => {
      await isFree;
      await route.continue();
    });
    await ask();
    await expect(button(question(page), 'Delete')).toBeDisabled();
    await expect(question(page)).not.toContainText('bert');
    answer();
    await expect(question(page)).toContainText(/They lose it too: \W*Clara/);
    await expect(button(question(page), 'Delete')).toBeEnabled();
  });

  test('of a view without an owner goes to all users', async ({ page }) => {
    await page.goto('savedviews');
    await button(card(page, first), `Delete the view \u2068${first}\u2069`).click();
    await expect(question(page)).toContainText('The view belongs to nobody, so all users lose it.');
    await button(question(page), 'Delete').click();
    await expect(page.getByText('No saved views yet.')).toBeVisible();
    await expect(save(page)).toHaveCount(0);
  });

  test('the access waits until the changes of the view are saved', async ({ page }) => {
    const id = await create(page, 'Bills');
    await page.goto('savedviews');
    const bills = card(page, 'Bills');
    const access = button(bills, 'Owner and access: \u2068Bills\u2069');
    await nameIn(bills).fill('My bills');
    await expect(access).toHaveAttribute('aria-disabled', 'true');
    await button(page, 'Discard changes').click();
    await access.click();
    const dialog = page.getByRole('dialog', { name: /^Owner and access/ });
    await expect(dialog).toContainText('This shares only the view.');
    const viewers = dialog.getByRole('group', { name: 'Who may see it' });
    await viewers.getByRole('combobox', { name: 'Users' }).fill('bert');
    await page.getByRole('option', { name: 'bert' }).click();
    // The open choices hide the rest of the dialog.
    await page.keyboard.press('Escape');
    await button(dialog, 'Save').click();
    await expect(dialog).toHaveCount(0);
    expect((await stored(page, id)).permissions?.view.users).toEqual([2]);
  });
});

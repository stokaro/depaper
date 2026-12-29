import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, shownDocuments, test } from './test.ts';

type View = components['schemas']['SavedView'];
type Rule = components['schemas']['SavedViewFilterRule'];

const rule = (rule_type: number, value: string | null): Rule => ({ rule_type, value });
/** 3 is "Tax 2026", 4 is "House", and 5 is "Car" below it. */
const tax = rule(6, '3');

const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const mark = (page: Page) => page.getByRole('main').getByText('Changed', { exact: true });
const views = (page: Page) => page.getByRole('main').getByRole('button', { name: /^Saved views/ });
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Main navigation' });
const entry = (page: Page, name: string | RegExp) => page.getByRole('menuitem', { name });
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Save the list as a view' });
const leaving = (page: Page) => page.getByRole('alertdialog', { name: /^Leave the changed view/ });
const press = (place: Locator | Page, name: string) =>
  place.getByRole('button', { name, exact: true }).click();
const back = 'Back to the filters of the view';

async function choose(page: Page, name: string | RegExp): Promise<void> {
  await views(page).click();
  await entry(page, name).click();
}

async function create(page: Page, data: object = {}): Promise<View> {
  const answer = await page.request.post('api/saved_views/', {
    data: { name: 'Taxes', filter_rules: [tax], ...data },
  });
  expect(answer.status()).toBe(201);
  return answer.json();
}
const stored = async (page: Page, id: number): Promise<View> =>
  (await page.request.get(`api/saved_views/${id}/`)).json();
const settings = async (page: Page) => (await (await page.request.get('api/ui_settings/')).json()).settings;

/** The questions of the list, without the small one whether something has changed. */
function questions(page: Page): URLSearchParams[] {
  const asked: URLSearchParams[] = [];
  page.on('request', (request) => {
    const { pathname, searchParams } = new URL(request.url());
    if (pathname.endsWith('/api/documents/') && !searchParams.has('fields')) asked.push(searchParams);
  });
  return asked;
}

async function chooseTag(page: Page, name: string): Promise<void> {
  await page.getByRole('region', { name: 'Filters' }).getByRole('button', { name: /^Tags/ }).click();
  await page.getByRole('option', { name }).click();
  await page.keyboard.press('Escape');
}

const form = (page: Page, name: string) => page.getByRole('radio', { name, exact: true });

/** The documents of the list, once they are there. */
async function loaded(page: Page): Promise<number[]> {
  await expect(page.locator('[data-document]').first()).toBeVisible();
  return shownDocuments(page);
}

test.beforeEach(({ page }) => ownArchive(page));

test.describe('a new view', () => {
  test.use({ expectedMessages: [/status of 400/] });

  test('takes its name from the only filter, and appears where the user wants it', async ({ page }) => {
    await page.goto('documents?tags__id__all=3&sort=title');
    const before = await loaded(page);
    await choose(page, /^Save as a new view/);
    const name = dialog(page).getByRole('textbox', { name: 'Name' });
    await expect(name).toHaveValue('Tax 2026');
    for (const place of ['Show it in the sidebar', 'Show it on the dashboard'])
      await dialog(page).getByRole('checkbox', { name: place }).press('Space');
    await dialog(page)
      .getByText(/^Picture: \W*Funnel/)
      .click();
    await dialog(page).getByRole('option', { name: 'Receipt' }).click();
    await press(dialog(page), 'Save');
    await expect(dialog(page)).toHaveCount(0);
    // The list stays as it is.
    await expect(page).toHaveURL(/documents\?tags__id__all=3&sort=title$/);
    const link = sidebar(page).getByRole('link', { name: 'Tax 2026' });
    await expect(link).toBeVisible();
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await page.getByRole('main').getByRole('link', { name: 'Tax 2026' }).click();
    await expect(heading(page)).toHaveText('Tax 2026');
    await expect.poll(() => shownDocuments(page)).toEqual(before);
    await expect(link).toHaveAttribute('aria-current', 'page');
    const [, id] = /view\/(\d+)$/.exec(page.url()) ?? [];
    expect(await stored(page, Number(id))).toMatchObject({
      icon: 'receipt',
      filter_rules: [tax],
      sort_field: 'title',
      sort_reverse: false,
      display_mode: 'smallCards',
      owner: 1,
    });
  });

  test('with a name that is taken stays open with its entries', async ({ page }) => {
    await create(page);
    await page.goto('documents?tags__id__all=3&correspondent__id__in=1');
    await choose(page, /^Save as a new view/);
    const name = dialog(page).getByRole('textbox', { name: 'Name' });
    await expect(name).toHaveValue('');
    await expect(dialog(page).getByRole('button', { name: 'Save', exact: true })).toBeDisabled();
    await name.fill('Taxes');
    await dialog(page).getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
    await press(dialog(page), 'Save');
    await expect(name).toHaveAccessibleDescription(/this name and this owner exists already/);
    await expect(name).toHaveValue('Taxes');
    await expect(dialog(page).getByRole('checkbox', { name: 'Show it in the sidebar' })).toBeChecked();
    await name.fill('Taxes of the bank');
    await name.press('Enter');
    await expect(dialog(page)).toHaveCount(0);
    await expect(sidebar(page).getByRole('link', { name: 'Taxes of the bank' })).toBeVisible();
  });

  test('shows a reason of the server for the rules', async ({ page }) => {
    await page.goto('documents?tags__id__all=3');
    await page.route('**/api/saved_views/', (route) =>
      route.request().method() === 'POST'
        ? route.fulfill({ status: 400, json: { filter_rules: { non_field_errors: ['No list of rules.'] } } })
        : route.fallback(),
    );
    await choose(page, /^Save as a new view/);
    await press(dialog(page), 'Save');
    await expect(dialog(page).getByRole('alert')).toContainText('No list of rules.');
  });

  test('names a filter that it cannot keep, and waits until it is gone', async ({ page }) => {
    await page.goto('documents?tags__id__all=3&title__istartswith=Tax');
    await choose(page, /^Save as a new view/);
    await dialog(page).getByRole('textbox', { name: 'Name' }).fill('Taxes');
    const save = dialog(page).getByRole('button', { name: 'Save', exact: true });
    await expect(dialog(page)).toContainText(/cannot keep this filter.*Title.*Tax/s);
    await expect(save).toBeDisabled();
    await dialog(page)
      .getByRole('button', { name: /^Leave this filter out/ })
      .click();
    await expect(page).toHaveURL(/documents\?tags__id__all=3$/);
    await expect(dialog(page)).not.toContainText('cannot keep');
    await save.click();
    await expect(dialog(page)).toHaveCount(0);
  });

  test('takes the IDs of views that are gone out of the lists of the user', async ({ page }) => {
    const { id } = await create(page);
    const saved_views = { sidebar_views_visible_ids: [777, id], dashboard_views_visible_ids: [778] };
    await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
    await page.goto('documents?tags__id__all=4');
    await expect(sidebar(page).getByRole('link', { name: 'Taxes' })).toBeVisible();
    await choose(page, /^Save as a new view/);
    await dialog(page).getByRole('checkbox', { name: 'Show it in the sidebar' }).press('Space');
    await press(dialog(page), 'Save');
    await expect(sidebar(page).getByRole('link', { name: 'House' })).toBeVisible();
    await expect
      .poll(async () => (await settings(page)).saved_views)
      .toMatchObject({ sidebar_views_visible_ids: [id, id + 1], dashboard_views_visible_ids: [778] });
  });
});

test.describe('the page of a view', () => {
  test('has a mark while something is changed, and none after the way back by hand', async ({ page }) => {
    const { id } = await create(page, { display_mode: 'table' });
    await page.goto(`view/${id}`);
    await expect(heading(page)).toHaveText('Taxes');
    await expect(page).toHaveTitle('Taxes – Depaper');
    await expect(mark(page)).toHaveCount(0);
    await form(page, 'Large cards').click();
    await expect(mark(page)).toBeVisible();
    await expect(views(page)).toHaveAccessibleName('Saved views, this one is changed');
    await page.reload();
    await expect(mark(page)).toBeVisible();
    await expect(form(page, 'Large cards')).toBeChecked();
    await form(page, 'Table').click();
    await expect(mark(page)).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`view/${id}$`));
    // The plain list has a form of its own.
    await sidebar(page).getByRole('link', { name: 'Documents' }).click();
    await expect(form(page, 'Small cards')).toBeChecked();
  });

  test('gets its own filters back with the control that removes filters', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    const before = await loaded(page);
    await expect(page.getByRole('button', { name: back })).toHaveCount(0);
    await page.getByRole('button', { name: /^Remove the filter: \W*Tags/ }).click();
    await expect(mark(page)).toBeVisible();
    await expect.poll(() => shownDocuments(page)).not.toEqual(before);
    await press(page, back);
    await expect(mark(page)).toHaveCount(0);
    await expect.poll(() => shownDocuments(page)).toEqual(before);
  });

  test('is not changed by another page of the list', async ({ page }) => {
    const { id } = await create(page, { filter_rules: [] });
    await page.goto(`view/${id}`);
    await page.getByRole('button', { name: 'Next page' }).first().click();
    await expect(page).toHaveURL(new RegExp(`view/${id}\\?page=2$`));
    await expect(mark(page)).toHaveCount(0);
  });

  test('keeps its filters with an address that names only another order', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    const before = await loaded(page);
    await page.goto(`documents?view=${id}&sort=title`);
    await expect(mark(page)).toBeVisible();
    await expect.poll(async () => (await loaded(page)).toSorted()).toEqual(before.toSorted());
  });

  test('has an older address with the same documents', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    const before = await loaded(page);
    await page.goto(`documents?view=${id}`);
    await expect(page).toHaveURL(new RegExp(`/view/${id}$`));
    await expect.poll(() => shownDocuments(page)).toEqual(before);
  });

  test('of a view that is gone leads to the missing page, and the sidebar loses it', async ({ page }) => {
    const { id } = await create(page);
    const saved_views = { sidebar_views_visible_ids: [id] };
    await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
    await page.goto('dashboard');
    await expect(sidebar(page).getByRole('link', { name: 'Taxes' })).toBeVisible();
    expect((await page.request.delete(`api/saved_views/${id}/`)).ok()).toBe(true);
    await page.goto(`view/${id}`);
    await expect(page).toHaveURL(/\/404$/);
    await expect(sidebar(page).getByRole('link', { name: 'Documents' })).toBeVisible();
    await expect(sidebar(page).getByRole('link', { name: 'Taxes' })).toHaveCount(0);
  });

  test('sends one question with all rules', async ({ page }) => {
    const asked = questions(page);
    const { id } = await create(page, {
      filter_rules: [rule(6, '3'), rule(6, '4'), rule(3, null), rule(7, 'true'), rule(9, '2004-05-01')],
    });
    await page.goto(`view/${id}`);
    await expect.poll(() => asked.length).toBeGreaterThan(0);
    expect(Object.fromEntries(asked[0] ?? [])).toMatchObject({
      tags__id__all: '3,4',
      correspondent__isnull: 'true',
      is_tagged: 'true',
      created__date__gte: '2004-05-02',
    });
  });
});

test.describe('a changed view', () => {
  test('asks before the user leaves it, and can be saved on the way', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await page.getByRole('button', { name: /^Order/ }).click();
    await page.getByRole('menuitemradio', { name: 'Title' }).click();
    await page.keyboard.press('Escape');
    await expect(mark(page)).toBeVisible();
    const dashboard = sidebar(page).getByRole('link', { name: 'Dashboard' });
    await dashboard.click();
    await press(leaving(page), 'Stay here');
    await expect(mark(page)).toBeVisible();
    await dashboard.click();
    await press(leaving(page), 'Save and leave');
    await expect(heading(page)).toHaveText('Dashboard');
    expect(await stored(page, id)).toMatchObject({ sort_field: 'title', filter_rules: [tax], name: 'Taxes' });
    await page.goto(`view/${id}`);
    await expect(page.getByRole('button', { name: /^Order: \W*Title/ })).toBeVisible();
    await expect(mark(page)).toHaveCount(0);
  });

  test('is the saved one again after leaving without a save', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await press(leaving(page), 'Leave and discard');
    await expect(heading(page)).toHaveText('Dashboard');
    await sidebar(page).getByRole('link', { name: 'Documents' }).click();
    await choose(page, 'Taxes');
    await expect(heading(page)).toHaveText('Taxes');
    await expect(form(page, 'Small cards')).toBeChecked();
    expect((await stored(page, id)).display_mode).toBeNull();
  });

  test('asks nothing when the user does not want that', async ({ page }) => {
    const { id } = await create(page);
    const saved_views = { warn_on_unsaved_change: false };
    await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await expect(heading(page)).toHaveText('Dashboard');
  });

  test('waits while the user looks at a document of it, and asks after that', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    const [first] = await loaded(page);
    const title = page.locator(`[data-document="${first}"] a[href*="/details"]`).first();
    await title.click();
    await expect(page).toHaveURL(new RegExp(`documents/${first}/details`));
    await press(page, 'Back to the list');
    await expect(heading(page)).toHaveText('Taxes');
    await expect(mark(page)).toBeVisible();
    await title.click();
    await expect(page).toHaveURL(new RegExp(`documents/${first}/details`));
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await press(leaving(page), 'Save and leave');
    await expect(heading(page)).toHaveText('Dashboard');
    expect((await stored(page, id)).display_mode).toBe('table');
  });

  test('is saved with the menu, and only its filters, order, form and fields', async ({ page }) => {
    const { id } = await create(page, { icon: 'house' });
    const sent: object[] = [];
    page.on('request', (request) => {
      if (request.method() === 'PATCH') sent.push(request.postDataJSON());
    });
    await page.goto(`view/${id}`);
    await chooseTag(page, 'House');
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`view/${id}$`));
    expect(sent).toEqual([
      {
        filter_rules: [tax, rule(6, '4')],
        sort_field: null,
        sort_reverse: false,
        display_mode: null,
        display_fields: null,
      },
    ]);
    expect(await stored(page, id)).toMatchObject({ name: 'Taxes', icon: 'house' });
  });

  test('does not cover the change of somebody else', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    await page.request.patch(`api/saved_views/${id}/`, { data: { filter_rules: [rule(6, '4')] } });
    await choose(page, 'Save the view');
    const words = page.getByRole('alert').filter({ hasText: /was changed meanwhile\. Nothing was saved/ });
    await expect(words).toBeVisible();
    // A popup would cover the controls that the user needs now.
    await expect(page.getByRole('alertdialog')).toHaveCount(0);
    expect(await stored(page, id)).toMatchObject({ filter_rules: [rule(6, '4')], display_mode: null });
    await expect(mark(page)).toBeVisible();
    // The user knows it now, and wants the own state all the same.
    await press(words, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    await expect(words).toHaveCount(0);
    expect(await stored(page, id)).toMatchObject({ filter_rules: [tax], display_mode: 'table' });
  });

  test('does not cover it either when the page has heard of it before the save', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    await page.request.patch(`api/saved_views/${id}/`, { data: { filter_rules: [rule(6, '4')] } });
    // After a new load, the page knows the newer state, and the address still has the one of this user.
    await page.reload();
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(page.getByText(/was changed meanwhile\. Nothing was saved/)).toBeVisible();
    expect((await stored(page, id)).filter_rules).toEqual([rule(6, '4')]);
  });

  test('can come back after the own save, and is saved without a question', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    await form(page, 'Large cards').click();
    await expect(form(page, 'Large cards')).toBeChecked();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    await page.goBack();
    await expect(form(page, 'Table')).toBeChecked();
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).display_mode).toBe('table');
  });

  test('is saved on the way from a document, or the user reads there why not', async ({ page }) => {
    const { id } = await create(page);
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await page.locator('[data-document] a[href*="/details"]').first().click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await page.request.patch(`api/saved_views/${id}/`, { data: { filter_rules: [rule(6, '4')] } });
    await sidebar(page).getByRole('link', { name: 'Dashboard' }).click();
    await press(leaving(page), 'Save and leave');
    await expect(page.getByRole('alertdialog').filter({ hasText: 'was changed meanwhile' })).toBeVisible();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    expect((await stored(page, id)).display_mode).toBeNull();
  });
});

test.describe('a view of somebody else', () => {
  const permissions = ['view_document', 'view_savedview', 'change_savedview', 'add_savedview', 'view_tag'];
  const shared = { view: { users: [1], groups: [] }, change: { users: [], groups: [] } };

  test('can be changed for the moment and saved as a new one', async ({ page }) => {
    const { id } = await create(page, { owner: 2, set_permissions: shared });
    await asUser(page, { permissions });
    await page.goto(`view/${id}`);
    await expect(heading(page)).toHaveText('Taxes');
    const words = page.getByText('You may not change this view.');
    await expect(words).toHaveCount(0);
    await form(page, 'Table').click();
    // The user reads it after the first change, and not after all of the work.
    await expect(words).toBeVisible();
    await views(page).click();
    await expect(entry(page, 'Save the view')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await sidebar(page).getByRole('link', { name: 'Documents' }).click();
    await expect(leaving(page).getByRole('button')).toHaveText(['Stay here', 'Leave and discard']);
    await press(leaving(page), 'Stay here');
    await choose(page, /^Save as a new view/);
    await dialog(page).getByRole('textbox', { name: 'Name' }).fill('My taxes');
    await press(dialog(page), 'Save');
    await expect(dialog(page)).toHaveCount(0);
    expect(await stored(page, id + 1)).toMatchObject({
      name: 'My taxes',
      owner: 1,
      filter_rules: [tax],
      display_mode: 'table',
    });
    expect((await stored(page, id)).display_mode).toBeNull();
  });

  test('can name a tag that this user may not see, and a new view keeps the rule', async ({ page }) => {
    const tag = await page.request.post('api/tags/', { data: { name: 'Secret', owner: 2 } });
    const { id: secret } = await tag.json();
    const { id } = await create(page, {
      owner: 2,
      set_permissions: shared,
      filter_rules: [rule(17, String(secret)), tax],
    });
    await asUser(page, { permissions });
    await page.goto(`view/${id}`);
    await expect(page.getByText('names a tag that was deleted or that you may not see')).toBeVisible();
    await choose(page, /^Save as a new view/);
    await dialog(page).getByRole('textbox', { name: 'Name' }).fill('My taxes');
    await press(dialog(page), 'Save');
    await expect(dialog(page)).toHaveCount(0);
    expect((await stored(page, id + 1)).filter_rules).toEqual([rule(17, String(secret)), tax]);
  });
});

test.describe('a rule', () => {
  test('for a deleted tag stays until the user takes it out', async ({ page }) => {
    const { id: gone } = await (await page.request.post('api/tags/', { data: { name: 'Old' } })).json();
    const { id } = await create(page, { filter_rules: [rule(6, String(gone)), tax] });
    expect((await page.request.delete(`api/tags/${gone}/`)).ok()).toBe(true);
    await page.goto(`view/${id}`);
    await expect(page.getByText('No document matches these filters.')).toBeVisible();
    await expect(page.getByText('names a tag that was deleted or that you may not see')).toBeVisible();
    // Another tag in the same filter leaves the rule alone.
    await chooseTag(page, 'House');
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([rule(6, String(gone)), tax, rule(6, '4')]);
    await page.getByRole('button', { name: /^Remove it from the filter/ }).click();
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([tax, rule(6, '4')]);
  });

  for (const [kind, type, name] of [
    ['correspondents', 26, 'correspondent'],
    ['document_types', 28, 'document type'],
    ['storage_paths', 30, 'storage path'],
  ] as const)
    test(`for a deleted object is named by its kind (${kind})`, async ({ page }) => {
      const data = { name: 'Old', ...(kind === 'storage_paths' && { path: 'old' }) };
      const { id: gone } = await (await page.request.post(`api/${kind}/`, { data })).json();
      const { id } = await create(page, { filter_rules: [rule(type, String(gone))] });
      expect((await page.request.delete(`api/${kind}/${gone}/`)).ok()).toBe(true);
      await page.goto(`view/${id}`);
      await expect(page.getByText(`names a ${name} that was deleted or that you may not see`)).toBeVisible();
      await page.getByRole('button', { name: /^Remove it from the filter/ }).click();
      await expect(page.locator('[data-document]').first()).toBeVisible();
      await expect(mark(page)).toBeVisible();
    });

  test('that the list cannot use is named, and stays when another filter changes', async ({ page }) => {
    const query = rule(42, '["x"]');
    const invalid = rule(21, 'invalid');
    const { id } = await create(page, { filter_rules: [query, tax, invalid] });
    await page.goto(`view/${id}`);
    await expect(page.getByText(/cannot use \W*2\W* rules of this view yet/)).toBeVisible();
    await expect(page.locator('[data-document]').first()).toBeVisible();
    await expect(mark(page)).toHaveCount(0);
    await chooseTag(page, 'House');
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([query, tax, rule(6, '4'), invalid]);
    await page.getByRole('button', { name: /^Take this rule out: \W*A query of custom fields/ }).click();
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([tax, rule(6, '4'), invalid]);
  });

  test('that asks for similar documents survives a change and reload', async ({ page }) => {
    const asked = questions(page);
    const similar = rule(21, '101');
    const { id } = await create(page, { filter_rules: [similar] });
    await page.goto(`view/${id}`);
    await loaded(page);
    expect(asked.at(-1)?.get('more_like_id')).toBe('101');
    await expect(page.getByText(/cannot use/)).toHaveCount(0);
    await chooseTag(page, 'House');
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([similar, rule(6, '4')]);
    await page.reload();
    await loaded(page);
    expect(asked.at(-1)?.get('more_like_id')).toBe('101');
  });

  test('about a custom field filters the list, and the column of the field sorts it', async ({ page }) => {
    const asked = questions(page);
    const query = '["AND",[[8,"exists",true]]]';
    const { id } = await create(page, {
      filter_rules: [rule(42, query)],
      sort_field: 'custom_field_8',
      display_mode: 'table',
      display_fields: ['title', 'custom_field_8'],
    });
    await page.goto(`view/${id}`);
    const amount = page.getByRole('columnheader', { name: 'Amount' });
    await expect(amount).toHaveAttribute('aria-sort', 'ascending');
    await loaded(page);
    const sent = Object.fromEntries(asked.at(-1) ?? []);
    expect(sent).toMatchObject({ custom_field_query: query, ordering: 'custom_field_8' });
    await expect(page.getByText(/cannot use/)).toHaveCount(0);
    await expect(page.getByRole('button', { name: /^Order: \W*Amount/ })).toBeVisible();
    await amount.click();
    await expect(amount).toHaveAttribute('aria-sort', 'descending');
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect(await stored(page, id)).toMatchObject({
      filter_rules: [rule(42, query)],
      sort_field: 'custom_field_8',
      sort_reverse: true,
    });
  });

  test('that would begin to filter goes away with the save, and the page says so before', async ({
    page,
  }) => {
    const { id } = await create(page, { filter_rules: [rule(48, 'invoice'), rule(49, 'note')] });
    await page.goto(`view/${id}`);
    await expect(page.getByText('The rule stays in the view.')).toBeVisible();
    await page.getByRole('main').getByRole('searchbox').fill('');
    await expect(page.getByText('So it goes away when you save the view.')).toBeVisible();
    await expect(page.getByText('The rule stays in the view.')).toHaveCount(0);
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect((await stored(page, id)).filter_rules).toEqual([]);
  });

  test('gives the focus to a neighbor when its button goes away', async ({ page }) => {
    const { id } = await create(page, { filter_rules: [rule(42, '["x"]'), rule(17, '998'), tax] });
    await page.goto(`view/${id}`);
    const header = page.getByRole('main').locator('header');
    for (const name of [/^Take this rule out/, /^Remove it from the filter/, new RegExp(`^${back}$`)]) {
      const button = page.getByRole('button', { name });
      await button.press('Enter');
      await expect(button).toHaveCount(0);
      await expect(header.locator('button:focus')).toHaveCount(1);
    }
  });

  test('of each kind survives a change of the form', async ({ page }) => {
    const values: Record<number, string> = {
      5: 'false',
      7: 'true',
      18: 'false',
      34: 'false',
      41: 'false',
      50: 'false',
    };
    const older = [8, 9, 13, 14];
    const filter_rules = Array.from({ length: 51 }, (_, type) => type)
      .filter((type) => !older.includes(type))
      .map((type) => {
        const isDay = [15, 16, 43, 44, 45, 46].includes(type);
        const isText = [0, 1, 19, 20, 36, 42, 47, 48, 49].includes(type);
        return rule(type, values[type] ?? (isDay ? '2024-05-01' : isText ? `word${type}` : '3'));
      });
    const { id } = await create(page, { filter_rules });
    await page.goto(`view/${id}`);
    await form(page, 'Table').click();
    await expect(mark(page)).toBeVisible();
    await choose(page, 'Save the view');
    await expect(mark(page)).toHaveCount(0);
    expect(await stored(page, id)).toMatchObject({ filter_rules, display_mode: 'table' });
  });
});

test('two correspondent rules stay until a new choice replaces both', async ({ page }) => {
  const rules = [rule(3, '1'), rule(26, '2')];
  const { id } = await create(page, { filter_rules: rules });
  await page.goto(`view/${id}`);
  await form(page, 'Table').click();
  await choose(page, 'Save the view');
  await expect(mark(page)).toHaveCount(0);
  expect((await stored(page, id)).filter_rules).toEqual(rules);
  const filters = page.getByRole('region', { name: 'Filters' });
  await filters
    .getByRole('button', { name: /^Correspondent/ })
    .first()
    .click();
  await page.getByRole('option', { name: 'Cobalt Telecom' }).click();
  await page.keyboard.press('Escape');
  await expect(mark(page)).toBeVisible();
  await choose(page, 'Save the view');
  await expect(mark(page)).toHaveCount(0);
  expect((await stored(page, id)).filter_rules).toEqual([rule(26, '3')]);
});

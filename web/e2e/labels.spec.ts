import type { Page } from '@playwright/test';
import { asUser, comeBack, documentCount, expect, modKey, ownArchive, sentChanges, test } from './test.ts';

type Resource = 'tags' | 'correspondents' | 'document_types' | 'storage_paths';

/** The name of a row also has the tag above it, and on a phone the number of documents. */
const row = (page: Page, name: string) =>
  page.getByRole('row', { name: new RegExp(`^${name}(?: below .*|\\W*\\d+\\W* documents?)?$`) });
const names = (page: Page) =>
  page.locator('tbody [role=rowheader]').evaluateAll((cells) =>
    // Only the name itself, without the text for screen readers.
    cells.map((cell) => cell.querySelector('[dir=auto]')?.textContent),
  );
const button = (page: Page, name: string | RegExp) => page.getByRole('button', { name });
const question = (page: Page) => page.getByRole('alertdialog', { name: 'Delete for good?' });
/** The line below the list. */
const line = (page: Page, text: RegExp) => page.locator('main').getByRole('status').filter({ hasText: text });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
/** A press on the box of a row. The real one is not visible. */
const choose = (page: Page, name: string) => row(page, name).locator('label').click();
const deleteButton = (page: Page) => page.getByRole('button', { name: 'Delete', exact: true });
const selectAll = (page: Page) => button(page, /^Select all/).click();

const create = async (page: Page, resource: Resource, label: object): Promise<number> => {
  const answer = await page.request.post(`api/${resource}/`, { data: label });
  expect(answer.ok()).toBe(true);
  return (await answer.json()).id;
};
const change = async (page: Page, resource: Resource, id: number, label: object) =>
  expect((await page.request.patch(`api/${resource}/${id}/`, { data: label })).ok()).toBe(true);
const stored = async (page: Page, resource: Resource, id: number) =>
  (await page.request.get(`api/${resource}/${id}/?full_perms=true`)).json();

interface ManyChange {
  operation: string;
  objects: number[];
  expected_ids?: number[];
}

/** The bodies of the requests for many labels. */
function manyChanges(page: Page): ManyChange[] {
  const sent: ManyChange[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/api/bulk_edit_objects/')) sent.push(request.postDataJSON());
  });
  return sent;
}

/** The values of `ordering` in the requests for the list. */
function orders(page: Page): (string | null)[] {
  const sent: (string | null)[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    if (url.pathname.endsWith('/api/tags/') && url.searchParams.has('is_top'))
      sent.push(url.searchParams.get('ordering'));
  });
  return sent;
}

test.beforeEach(({ page }) => ownArchive(page));
// The page asks for the second page once more after its last entry is gone.
test.use({ expectedMessages: [/404/] });

test('opens the list of each kind, also at an older address and at an unknown one', async ({ page }) => {
  for (const [address, title] of [
    ['tags', 'Tags'],
    ['attributes/nothing', 'Tags'],
    ['correspondents', 'Correspondents'],
    ['documentproperties/documenttypes', 'Document types'],
    ['storagepaths', 'Storage paths'],
    ['documentproperties/customfields', 'Custom fields'],
  ] as const) {
    await page.goto(address);
    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
    const tabs = page.getByRole('navigation', { name: 'Attributes' });
    await expect(tabs.getByRole('link', { name: title })).toHaveAttribute('aria-current', 'page');
  }
});

test('leads to the first list that the user may see', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_documenttype'] });
  await page.goto('attributes/tags');
  await expect(page.getByRole('heading', { level: 1, name: 'Document types' })).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Attributes' }).getByRole('link')).toHaveCount(1);
});

test('shows tags as a tree, and a found tag with everything below it', async ({ page }) => {
  const top = await create(page, 'tags', { name: 'Garden' });
  const middle = await create(page, 'tags', { name: 'Pond', parent: top });
  await create(page, 'tags', { name: 'Fish', parent: middle });
  await page.goto('attributes/tags');
  await expect(line(page, /^\W*15\W* tags$/)).toBeVisible();
  const all = await names(page);
  expect(all.slice(all.indexOf('Garden'), all.indexOf('Garden') + 3)).toEqual(['Garden', 'Pond', 'Fish']);
  await expect(page.getByRole('rowheader', { name: /^Fish/ })).toHaveText(/below \W*Pond/);

  const filter = page.getByRole('searchbox', { name: 'Name contains' });
  await filter.fill('pon');
  await expect(line(page, /^\W*2\W* tags$/)).toBeVisible();
  expect(await names(page)).toEqual(['Pond', 'Fish']);
  await expect(page).toHaveURL(/\?name=pon$/);
  await filter.press('Escape');
  await expect(line(page, /^\W*15\W* tags$/)).toBeVisible();
  await expect(filter).toBeFocused();

  await filter.fill('nobody has this');
  await expect(page.getByText(/^No name contains/)).toBeVisible();
});

test('selects and deletes the entries of all pages, and the question says how many', async ({ page }) => {
  const present: { results: { id: number }[] } = await (
    await page.request.get('api/correspondents/?page_size=100')
  ).json();
  await page.request.post('api/bulk_edit_objects/', {
    data: {
      object_type: 'correspondents',
      operation: 'delete',
      objects: present.results.map(({ id }) => id),
    },
  });
  const ids: number[] = [];
  for (let index = 1; index <= 30; index += 1)
    ids.push(await create(page, 'correspondents', { name: `Office ${String(index).padStart(2, '0')}` }));
  const sent = manyChanges(page);
  await page.goto('attributes/correspondents');
  await expect(page.getByText(/^of \W*2\W*$/)).toBeVisible();
  await selectAll(page);
  await expect(line(page, /30\W* of \W*30\W* selected/)).toBeVisible();
  // The selection stays on the way to the next page.
  await button(page, 'Next page').click();
  await expect(row(page, 'Office 30')).toHaveAttribute('aria-selected', 'true');
  await deleteButton(page).click();
  await expect(question(page)).toContainText(/30\W* correspondents go away/);
  await expect(question(page)).toContainText('The documents stay.');
  await question(page).getByRole('button', { name: 'Delete' }).click();
  await expect(notice(page, /30\W* correspondents deleted/)).toBeVisible();
  await expect(page.getByText('There are no correspondents yet.')).toBeVisible();
  expect(sent.map(({ objects }) => objects.toSorted((one, other) => one - other))).toEqual([ids]);
});

test('knows on the next page that a chosen entry is gone', async ({ page }) => {
  const present: { results: { id: number }[] } = await (
    await page.request.get('api/correspondents/?page_size=100')
  ).json();
  const objects = present.results.map(({ id }) => id);
  await page.request.post('api/bulk_edit_objects/', {
    data: { object_type: 'correspondents', operation: 'delete', objects },
  });
  const ids: number[] = [];
  for (let index = 1; index <= 30; index += 1)
    ids.push(await create(page, 'correspondents', { name: `Office ${String(index).padStart(2, '0')}` }));
  const sent = manyChanges(page);
  await page.goto('attributes/correspondents');
  await selectAll(page);
  await expect(line(page, /30\W* of \W*30\W* selected/)).toBeVisible();
  await page.request.delete(`api/correspondents/${ids[2]}/`);
  await button(page, 'Next page').click();
  await expect(line(page, /29\W* of \W*29\W* selected/)).toBeVisible();
  await deleteButton(page).click();
  await expect(question(page)).toContainText(/29\W* correspondents go away/);
  await question(page).getByRole('button', { name: 'Delete' }).click();
  await expect(notice(page, /29\W* correspondents deleted/)).toBeVisible();
  expect(sent).toHaveLength(1);
});

test('shows each name, also beside a long pattern and on the last level', async ({ page }) => {
  const pattern = '^(invoice|bill|rechnung)\\s+\\d+.*from the (water|power) company of the whole country$';
  await change(page, 'tags', 5, { matching_algorithm: 4, match: pattern });
  let parent = 5;
  for (const name of ['Second level', 'Third level', 'Fourth level', 'Fifth level'])
    parent = await create(page, 'tags', { name, parent });
  const long = 'The administration of all houses and gardens beside the river and behind the old mill';
  await create(page, 'correspondents', { name: long });
  await create(page, 'correspondents', { name: `${long} of Bert`, owner: 2 });
  const isCut = (name: string) =>
    page
      .getByRole('row', { name: new RegExp(`^${name}`) })
      .locator('[dir=auto]')
      .last()
      .evaluate((node) => ({
        isCut: node.scrollWidth > node.clientWidth,
        hasDots:
          getComputedStyle(node).textOverflow === 'ellipsis' && getComputedStyle(node).display !== 'grid',
      }));
  for (const width of [1280, 1024, 768]) {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('attributes/tags');
    for (const name of ['Car', 'Second level', 'Third level', 'Fourth level', 'Fifth level'])
      await expect.poll(() => isCut(name)).toMatchObject({ isCut: false });
    await page.goto('attributes/correspondents');
    for (const name of [`${long}$`, `${long} of Bert$`])
      await expect.poll(() => isCut(name)).toEqual({ isCut: true, hasDots: true });
  }
});

test.describe('in German', () => {
  test.use({ locale: 'de-DE' });

  test('needs no more room than a small window has', async ({ page }) => {
    await change(page, 'tags', 5, {
      matching_algorithm: 4,
      match: '^(invoice|bill|rechnung)\\s+\\d+.*company$',
    });
    for (const width of [1280, 1024, 768])
      for (const list of ['tags', 'correspondents', 'documenttypes']) {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(`attributes/${list}`);
        const table = page.getByRole('grid');
        await expect(table).toContainText('Automatische Zuordnung');
        const tooWide = await table.evaluate((node) => node.scrollWidth - node.clientWidth);
        expect(tooWide, `${list}, ${width} pixels`).toBeLessThanOrEqual(0);
      }
  });
});

test('chooses nothing that the filter hides', async ({ page }) => {
  await page.goto('attributes/tags');
  await selectAll(page);
  await expect(line(page, /selected/)).toBeVisible();
  // An address with another filter, as after the back button.
  await page.evaluate(() => {
    history.pushState(history.state, '', `${location.pathname}?name=Car`);
    dispatchEvent(new PopStateEvent('popstate', { state: history.state }));
  });
  await expect(row(page, 'House')).toHaveCount(0);
  await expect(row(page, 'Car')).toBeVisible();
  await expect(line(page, /selected/)).toHaveCount(0);
  await expect(deleteButton(page)).toHaveAttribute('aria-disabled', 'true');

  // The answer for all pages comes after the user has typed another name.
  let answer = () => {};
  const waiting = new Promise<void>((resolve) => {
    answer = resolve;
  });
  await page.goto('attributes/tags');
  await expect(row(page, 'House')).toBeVisible();
  await page.route('**/api/tags/?*', async (route) => {
    if (!route.request().url().includes('name__icontains')) await waiting;
    await route.fallback();
  });
  await selectAll(page);
  await page.getByRole('searchbox', { name: 'Name contains' }).fill('Car');
  await expect(row(page, 'House')).toHaveCount(0);
  const late = page.waitForResponse((response) => !response.url().includes('name__icontains'));
  answer();
  await (await late).finished();
  await expect(button(page, /^Select all/)).not.toHaveAttribute('aria-disabled', 'true');
  await expect(line(page, /selected/)).toHaveCount(0);
  // The user has changed the filter, and that is no error.
  await expect(notice(page, /./)).toHaveCount(0);
});

test('says which other tags go away with a tag', async ({ page }) => {
  await page.goto('attributes/tags');
  await button(page, /^Delete \W*Flat/).click();
  await expect(question(page)).toContainText(/The tag “\W*Flat\W*” goes away/);
  await expect(question(page)).toContainText(/2\W* more tags that lie below/);
  await question(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(button(page, /^Delete \W*Flat/)).toBeFocused();

  await choose(page, 'Flat');
  await choose(page, 'Kitchen');
  await deleteButton(page).click();
  await expect(question(page)).toContainText(/2\W* tags go away/);
  await expect(question(page)).toContainText(/1\W* more tag that lies below/);
  await question(page).getByRole('button', { name: 'Delete' }).click();
  await expect(notice(page, /3\W* tags deleted/)).toBeVisible();
  await expect(row(page, 'Appliances')).toHaveCount(0);
  await expect(line(page, /^\W*9\W* tags$/)).toBeVisible();
});

/** React Aria tells a table with this event that it gets the focus back. The table hears it after a pause, or never. */
const delayFocus = (page: Page, pause?: number) =>
  page.evaluate((pause) => {
    const name = 'react-aria-focus-scope-restore';
    const late = new WeakSet<Event>();
    const delay = (event: Event) => {
      if (late.has(event)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (pause === undefined) return;
      const again = new CustomEvent(name, { bubbles: true, cancelable: true });
      late.add(again);
      setTimeout(() => event.target?.dispatchEvent(again), pause);
    };
    addEventListener(name, delay, { capture: true });
  }, pause);

test('a slow page gives the focus back to the button of the question', async ({ page }) => {
  await page.goto('attributes/tags');
  await delayFocus(page, 1000);
  const flat = button(page, /^Delete \W*Flat/);
  await flat.click();
  await question(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(question(page)).toHaveCount(0);
  await expect(flat).toBeFocused();
});

test('a focus that does not come back goes to the page, but not after a click', async ({ page }) => {
  await page.goto('attributes/tags');
  await delayFocus(page);
  const cancel = question(page).getByRole('button', { name: 'Cancel' });
  await button(page, /^Delete \W*Flat/).click();
  await cancel.click();
  await expect(page.locator('#content')).toBeFocused();

  await button(page, /^Delete \W*Flat/).click();
  await cancel.click();
  await expect(question(page)).toHaveCount(0);
  await page.locator('body').dispatchEvent('pointerdown');
  await page.waitForTimeout(3000);
  await expect(page.locator('body')).toBeFocused();
});

test('sorts on the server: up, down, and then not anymore', async ({ page }) => {
  const sent = orders(page);
  await page.goto('attributes/tags');
  const title = page.getByRole('columnheader', { name: 'Documents' });
  await title.click();
  await expect(title).toHaveAttribute('aria-sort', 'ascending');
  await expect(page).toHaveURL(/\?sort=document_count$/);
  await title.click();
  await expect(title).toHaveAttribute('aria-sort', 'descending');
  await title.click();
  await expect(title).not.toHaveAttribute('aria-sort', /ascending|descending/);
  await expect(page).toHaveURL(/tags$/);
  expect(sent.slice(0, 3)).toEqual([null, 'document_count', '-document_count']);
});

test('keeps the number of rows, and everything else in the preferences', async ({ page }) => {
  const account = await asUser(page, { settings: { x_other: { a: 1 }, object_list_sizes: { other: 50 } } });
  for (let index = 0; index < 30; index += 1) await create(page, 'document_types', { name: `Type ${index}` });
  await page.goto('attributes/documenttypes?page=2');
  await expect(page.locator('tbody tr')).toHaveCount(12);
  await button(page, /Rows on a page/).click();
  await page.getByRole('option', { name: '100' }).click();
  await expect(page.locator('tbody tr')).toHaveCount(37);
  await expect.poll(() => account.writes).toBe(1);
  expect(account.settings).toMatchObject({
    x_other: { a: 1 },
    object_list_sizes: { other: 50, document_types: 100 },
  });
  await page.reload();
  await expect(page.locator('tbody tr')).toHaveCount(37);
});

test('offers nothing that the server refuses', async ({ page }) => {
  const seen = await create(page, 'tags', { name: 'Only to look at', owner: 2 });
  const shared = await create(page, 'tags', { name: 'To work with', owner: 2 });
  await change(page, 'tags', seen, { set_permissions: { view: { users: [3] } } });
  await change(page, 'tags', shared, { set_permissions: { change: { users: [3] } } });
  const rights = ['view_uisettings', 'view_tag', 'change_tag', 'delete_tag'];
  await asUser(page, { id: 3, permissions: rights });
  await page.goto('attributes/tags');
  await expect(row(page, 'Only to look at')).toBeVisible();
  await expect(button(page, 'New tag')).toHaveCount(0);

  // The reason for the pointer, for a screen reader, and after a press, because a finger has no pointer.
  const edit = button(page, /^Edit \W*Only to look at/);
  const reason = 'This entry belongs to somebody else, who has not allowed you to change it.';
  await expect(edit).toHaveAttribute('aria-disabled', 'true');
  await expect(edit).toHaveAccessibleDescription(reason);
  // A real pointer comes from somewhere.
  await page.mouse.move(600, 100);
  await edit.hover();
  await expect(page.getByRole('tooltip')).toHaveText(reason);
  // Playwright waits for a button that is enabled.
  await edit.click({ force: true });
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(notice(page, /has not allowed you to change it/)).toBeVisible();

  await expect(button(page, /^Edit \W*To work with/)).not.toHaveAttribute('aria-disabled', 'true');
  await expect(button(page, /^Delete \W*To work with/)).toHaveAttribute('aria-disabled', 'true');
  await choose(page, 'To work with');
  await expect(page.getByText(/1\W* of the selected entries belongs to somebody else/)).toBeVisible();
  for (const name of ['Change access', 'Delete'])
    await expect(page.getByRole('button', { name, exact: true })).toHaveAttribute('aria-disabled', 'true');
});

test('has no functions for a user who may only look', async ({ page }) => {
  await asUser(page, { id: 3, permissions: ['view_uisettings', 'view_tag'] });
  await page.goto('attributes/tags');
  await expect(row(page, 'Car')).toBeVisible();
  await expect(button(page, /^(?:Edit|Delete|New tag|Change access)/)).toHaveCount(0);
  // The number is no link without the right to see documents.
  await expect(row(page, 'Car').getByRole('link')).toHaveCount(0);
});

test('leads to the documents of an entry', async ({ page }) => {
  await page.goto('attributes/tags');
  const link = row(page, 'Car').getByRole('link', { name: /^Show \W*\d+\W* documents with \W*Car/ });
  const count = await link.textContent();
  await link.click();
  await expect(page).toHaveURL(/documents\?tags__id__all=5$/);
  await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${count}\\W* documents`));
});

test('changes the access of several entries together', async ({ page }) => {
  const sent = manyChanges(page);
  await change(page, 'tags', 5, { set_permissions: { view: { users: [2] } } });
  await page.goto('attributes/tags');
  await choose(page, 'Car');
  await choose(page, 'House');
  await button(page, 'Change access').click();
  const dialog = page.getByRole('dialog', { name: /Owner and access of \W*2/ });
  const group = dialog.getByRole('group', { name: 'Who may see it' });
  const users = group.getByRole('combobox', { name: 'Users' });
  await users.click();
  await users.fill('Clara Birch');
  await expect(page.getByRole('option')).toHaveText(['Clara Birch office']);
  await users.press('Enter');
  await expect(group.getByRole('grid', { name: 'Users' }).getByRole('row')).toHaveText(['Clara Birch']);
  expect(sent).toHaveLength(0);
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(notice(page, /Access of \W*2\W* entries changed/)).toBeVisible();
  expect(sent).toHaveLength(1);
  expect((await stored(page, 'tags', 5)).permissions.view.users).toEqual([2, 3]);
  expect((await stored(page, 'tags', 4)).permissions.view.users).toEqual([3]);
});

test('warns before own entries go to somebody else', async ({ page }) => {
  await asUser(page, { is_superuser: false });
  await change(page, 'tags', 5, { owner: 1 });
  await change(page, 'tags', 4, { owner: 1 });
  await change(page, 'tags', 2, { owner: null });
  const open = async (...names: string[]) => {
    await page.goto('attributes/tags');
    for (const name of names) await choose(page, name);
    await button(page, 'Change access').click();
    const dialog = page.getByRole('dialog', { name: /^Owner and access of/ });
    await dialog.getByRole('combobox', { name: 'Owner' }).fill('bert');
    await page.keyboard.press('Enter');
    await expect(dialog.getByRole('combobox', { name: 'Owner' })).toHaveValue('bert');
    return dialog;
  };
  const free: string = (await stored(page, 'tags', 2)).name;
  const warning = 'you may lose your own access';
  const dialog = await open('Car', 'House');
  // An entry with an owner keeps this one.
  await expect(dialog.getByText(warning)).toHaveCount(0);
  await dialog.getByText('Keep the present access').click();
  await expect(dialog.getByText(warning)).toBeVisible();
  // An entry without an owner gets the new one also together with the present access.
  await expect((await open('Car', free)).getByText(warning)).toBeVisible();
});

test('does not warn an administrator, who keeps the access to everything', async ({ page }) => {
  await change(page, 'tags', 5, { owner: 1 });
  await page.goto('attributes/tags');
  await choose(page, 'Car');
  await button(page, 'Change access').click();
  const dialog = page.getByRole('dialog', { name: /^Owner and access of/ });
  await dialog.getByText('Keep the present access').click();
  await dialog.getByRole('combobox', { name: 'Owner' }).fill('bert');
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('combobox', { name: 'Owner' })).toHaveValue('bert');
  await expect(dialog.getByText('you may lose your own access')).toHaveCount(0);
});

test('keeps what the user changes in the access of several entries while the server saves', async ({
  page,
}) => {
  let release = () => {};
  const isReleased = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/api/bulk_edit_objects/*', async (route) => {
    await isReleased;
    await route.continue();
  });
  const sent = manyChanges(page);
  await page.goto('attributes/tags');
  await choose(page, 'Car');
  await button(page, 'Change access').click();
  const dialog = page.getByRole('dialog', { name: /^Owner and access of/ });
  const users = dialog
    .getByRole('group', { name: 'Who may see it' })
    .getByRole('combobox', { name: 'Users' });
  await users.focus();
  await users.fill('bert');
  await users.press('Enter');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect.poll(() => sent.length).toBe(1);
  await users.fill('Clara Birch');
  await users.press('Enter');
  release();
  await expect(dialog.getByText(/^Saved, but without what you have entered since then/)).toBeVisible();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  expect((await stored(page, 'tags', 5)).permissions.view.users).toEqual([2, 3]);
});

test('follows the list when it loads again, also with the entries of all pages', async ({ page }) => {
  await page.goto('attributes/tags');
  await expect(row(page, 'Car')).toBeVisible();
  const count = await page.locator('tbody tr').count();
  await selectAll(page);
  await expect(line(page, new RegExp(`${count}\\W* of \\W*${count}\\W* selected`))).toBeVisible();
  await page.request.delete('api/tags/5/');
  await create(page, 'tags', { name: 'Garage' });
  /** The answer to "Select all" counts as new for a second. */
  const loadsAgain = (check: () => Promise<void>) =>
    expect(async () => {
      await comeBack(page);
      await check();
    }).toPass();
  // One is gone, and the new one is not chosen.
  await loadsAgain(() =>
    expect(line(page, new RegExp(`${count - 1}\\W* of \\W*${count}\\W* selected`))).toBeVisible({
      timeout: 500,
    }),
  );
  await expect(row(page, 'Garage')).toHaveAttribute('aria-selected', 'false');

  await page.goto('attributes/tags?name=House');
  await selectAll(page);
  await change(page, 'tags', 4, { name: 'House of Anna' });
  await loadsAgain(() => expect(row(page, 'House of Anna')).toBeVisible({ timeout: 500 }));
  await deleteButton(page).click();
  await expect(question(page)).toContainText(/The tag “\W*House of Anna\W*” goes away/);
});

test.describe('when something goes wrong', () => {
  test.use({ expectedMessages: [/400|403|404|409|ERR_|Failed to load|network|access control/i] });

  test('asks again before it deletes a tag that came below meanwhile', async ({ page }) => {
    await page.goto('attributes/tags');
    await expect(row(page, 'Car')).toBeVisible();
    // The list on the screen does not have this one.
    const garage = await create(page, 'tags', { name: 'Garage', parent: 5 });
    const sent = manyChanges(page);
    await button(page, /^Delete \W*Car/).click();
    await expect(question(page)).not.toContainText('below');
    const confirm = question(page).getByRole('button', { name: 'Delete' });
    await confirm.click();
    await expect(question(page)).toContainText('Nothing is deleted yet.');
    await expect(question(page)).toContainText(/1\W* more tag that lies below/);
    // The button has lost the focus, so a second Enter confirms nothing.
    await expect(question(page)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(question(page)).toBeVisible();
    expect(sent).toMatchObject([{ objects: [5], expected_ids: [5] }]);
    expect(await stored(page, 'tags', 5)).toMatchObject({ name: 'Car' });

    // One more comes while the question is open.
    const wheel = await create(page, 'tags', { name: 'Wheel', parent: garage });
    await confirm.click();
    await expect(question(page)).toContainText(/2\W* more tags that lie below/);
    await expect(question(page)).toBeFocused();
    await confirm.click();
    await expect(notice(page, /3\W* tags deleted/)).toBeVisible();
    await expect(question(page)).toHaveCount(0);
    expect(sent.at(-1)?.expected_ids?.toSorted((one, other) => one - other)).toEqual([5, garage, wheel]);
    await expect(row(page, 'Car')).toHaveCount(0);
    await expect(row(page, 'Garage')).toHaveCount(0);
  });

  test('keeps the selection when the user does not want to delete more', async ({ page }) => {
    await page.goto('attributes/tags');
    await choose(page, 'Car');
    await choose(page, 'House');
    await create(page, 'tags', { name: 'Garage', parent: 5 });
    await deleteButton(page).click();
    await question(page).getByRole('button', { name: 'Delete' }).click();
    await expect(question(page)).toContainText('Nothing is deleted yet.');
    await question(page).getByRole('button', { name: 'Cancel' }).click();
    await expect(row(page, 'Garage')).toBeVisible();
    for (const name of ['Car', 'House'])
      await expect(row(page, name)).toHaveAttribute('aria-selected', 'true');
    // The next question knows the new tag from the beginning.
    await deleteButton(page).click();
    await expect(question(page)).toContainText(/1\W* more tag that lies below/);
    await expect(question(page)).not.toContainText('Nothing is deleted yet.');
  });

  test('says on another page that nothing is deleted', async ({ page }) => {
    await page.goto('attributes/tags');
    await expect(row(page, 'Car')).toBeVisible();
    await create(page, 'tags', { name: 'Garage', parent: 5 });
    let release = () => {};
    const isReleased = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route('**/api/bulk_edit_objects/*', async (route) => {
      await isReleased;
      await route.continue();
    });
    await button(page, /^Delete \W*Car/).click();
    await question(page).getByRole('button', { name: 'Delete' }).click();
    await page.keyboard.press('Escape');
    await expect(question(page)).toHaveCount(0);
    await page
      .getByRole('navigation', { name: 'Attributes' })
      .getByRole('link', { name: 'Correspondents' })
      .click();
    await expect(page.getByRole('heading', { level: 1, name: 'Correspondents' })).toBeVisible();
    release();
    await expect(notice(page, /Nothing was deleted\. The entries or your rights have changed/)).toBeVisible();
    expect(await stored(page, 'tags', 5)).toMatchObject({ name: 'Car' });
  });

  test('goes to the first page when the last entry of the second one is gone', async ({ page }) => {
    for (let index = 1; index <= 19; index += 1)
      await create(page, 'document_types', { name: `Zz ${String(index).padStart(2, '0')}` });
    await page.goto('attributes/documenttypes?page=2');
    await button(page, /^Delete \W*Zz 19/).click();
    await question(page).getByRole('button', { name: 'Delete' }).click();
    await expect(page).toHaveURL(/documenttypes$/);
    await expect(page.locator('tbody tr')).toHaveCount(25);
  });

  test('says that nothing is deleted when an entry has gone away meanwhile', async ({ page }) => {
    await page.goto('attributes/tags');
    await choose(page, 'Car');
    await choose(page, 'House');
    await page.request.delete('api/tags/5/');
    await deleteButton(page).click();
    await question(page).getByRole('button', { name: 'Delete' }).click();
    await expect(notice(page, /Nothing was deleted\. The entries or your rights have changed/)).toBeVisible();
    await expect(row(page, 'Car')).toHaveCount(0);
    await expect(row(page, 'House')).toBeVisible();
  });

  test('says that nobody knows it when no answer comes', async ({ page }) => {
    await page.goto('attributes/tags');
    await page.route('**/api/bulk_edit_objects/*', async (route) => {
      await route.fetch();
      await route.abort();
    });
    await button(page, /^Delete \W*Car/).click();
    await question(page).getByRole('button', { name: 'Delete' }).click();
    await expect(notice(page, /nobody knows yet whether the entries are deleted/)).toBeVisible();
    await comeBack(page);
    await expect(row(page, 'Car')).toHaveCount(0);
  });

  test('shows a name that is taken at the name, and keeps the entries', async ({ page }) => {
    await create(page, 'tags', { name: 'Garden', owner: 1 });
    await page.goto('attributes/tags');
    await button(page, 'New tag').click();
    const dialog = page.getByRole('dialog', { name: 'New tag' });
    await dialog.getByRole('textbox', { name: 'Name' }).fill('Garden');
    await dialog.getByRole('button', { name: 'Create' }).click();
    const name = dialog.getByRole('textbox', { name: 'Name' });
    await expect(name).toHaveAccessibleDescription(/with this name/);
    await expect(name).toHaveValue('Garden');
  });

  test('shows a wrong expression at the pattern', async ({ page }) => {
    await page.goto('attributes/correspondents');
    await button(page, 'New correspondent').click();
    const dialog = page.getByRole('dialog', { name: 'New correspondent' });
    await dialog.getByRole('textbox', { name: 'Name' }).fill('Office');
    // The first rule of the list learns by itself and has no pattern.
    const pattern = dialog.getByRole('textbox', { name: 'Pattern' });
    await expect(dialog.getByText('Learns from the documents that have it already.')).toBeVisible();
    await expect(pattern).toHaveCount(0);
    await dialog.getByRole('button', { name: /Automatic assignment/ }).click();
    await page.getByRole('option', { name: 'Regular expression' }).click();
    await pattern.fill('(');
    await expect(dialog.getByRole('checkbox', { name: 'Ignore upper and lower case' })).toBeChecked();
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(pattern).toHaveAccessibleDescription(/no|not a regular expression/);
    // The pattern stays when the user looks at another rule.
    await dialog.getByRole('button', { name: /Automatic assignment/ }).click();
    await page.getByRole('option', { name: /^None/ }).click();
    await expect(pattern).toHaveCount(0);
    await dialog.getByRole('button', { name: /Automatic assignment/ }).click();
    await page.getByRole('option', { name: 'Any word' }).click();
    await expect(pattern).toHaveValue('(');
  });

  test('finds out whether a change without an answer has arrived', async ({ page }) => {
    await page.goto('attributes/tags');
    await page.route('**/api/tags/5/*', async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      await route.fetch();
      await route.abort();
    });
    await page.route('**/api/tags/5/', async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      await route.fetch();
      await route.abort();
    });
    await button(page, /^Edit \W*Car/).click();
    const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
    await dialog.getByRole('textbox', { name: 'Name' }).fill('Vehicle');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(notice(page, /Saved: \W*Vehicle/)).toBeVisible();
    await expect(dialog).toHaveCount(0);
  });

  test('knows its own name again after a lost answer, also with spaces around it', async ({ page }) => {
    await page.goto('attributes/tags');
    let isAway = false;
    // The change arrives. Its answer and the question after it get lost.
    await page.route('**/api/tags/5/**', async (route) => {
      if (route.request().method() === 'PATCH') {
        isAway = true;
        await route.fetch();
      }
      return isAway ? route.abort() : route.fallback();
    });
    await button(page, /^Edit \W*Car/).click();
    const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
    await dialog.getByRole('textbox', { name: 'Name' }).fill('  Vehicle ');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog.getByText(/nobody knows yet whether it has your changes/)).toBeVisible();
    await page.unroute('**/api/tags/5/**');
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog).toHaveCount(0);
    expect(await stored(page, 'tags', 5)).toMatchObject({ name: 'Vehicle' });
  });

  test('can be left while the server is busy, and a notice says how the save has ended', async ({ page }) => {
    const answers: ((action: 'fallback' | 'abort') => void)[] = [];
    await page.route('**/api/tags/', async (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      const action = await new Promise<'fallback' | 'abort'>((resolve) => answers.push(resolve));
      await route[action]();
    });
    await page.goto('attributes/tags');
    const dialog = page.getByRole('dialog', { name: 'New tag' });
    const send = async (name: string) => {
      const count = answers.length;
      await button(page, 'New tag').click();
      await dialog.getByRole('textbox', { name: 'Name' }).fill(name);
      await dialog.getByRole('button', { name: 'Create' }).click();
      await expect.poll(() => answers.length).toBe(count + 1);
      await dialog.getByRole('button', { name: 'Cancel' }).click();
      await expect(dialog).toHaveCount(0);
      // Another dialog is open when the answer comes. It must stay as it is.
      await button(page, 'New tag').click();
      await dialog.getByRole('textbox', { name: 'Name' }).fill('The next one');
    };
    const isUntouched = async () => {
      await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('The next one');
      await page.keyboard.press('Escape');
      await expect(dialog).toHaveCount(0);
    };
    const said = (text: RegExp) => expect(page.locator('body').getByText(text).first()).toBeVisible();

    await send('Garden');
    answers[0]?.('fallback');
    await said(/^Created: \W*Garden/);
    await isUntouched();
    await expect(row(page, 'Garden')).toBeVisible();

    // The user has this name already now.
    await send('Garden');
    answers[1]?.('fallback');
    await said(/^Not saved: \W*Garden/);
    await isUntouched();

    await send('Cellar');
    answers[2]?.('abort');
    await said(/nobody knows yet whether it has this entry: \W*Cellar/);
    await isUntouched();
  });
});

test('keeps what the user types while the server saves', async ({ page }) => {
  const answers: (() => void)[] = [];
  const sent: { method: string; body: object }[] = [];
  await page.route('**/api/tags/**', async (route) => {
    const method = route.request().method();
    if (method !== 'POST' && method !== 'PATCH') return route.fallback();
    sent.push({ method, body: route.request().postDataJSON() });
    await new Promise<void>((resolve) => answers.push(resolve));
    await route.fallback();
  });
  const isWaiting = (count: number) => expect.poll(() => answers.length).toBe(count);
  await page.goto('attributes/tags');
  await button(page, 'New tag').click();
  const creation = page.getByRole('dialog', { name: 'New tag' });
  await creation.getByRole('textbox', { name: 'Name' }).fill('Garden');
  await creation.getByRole('button', { name: 'Create' }).click();
  await isWaiting(1);
  await creation.getByRole('textbox', { name: 'Name' }).fill('Gardens');
  answers[0]?.();

  // The tag is there with the first name, so the dialog goes on with a change of it.
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await expect(dialog.getByText(/^Saved, but without what you have entered since then/)).toBeVisible();
  await expect(name).toHaveValue('Gardens');
  await expect(name).toBeFocused();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await isWaiting(2);
  await dialog.getByRole('checkbox', { name: /inbox/i }).focus();
  await page.keyboard.press('Space');
  answers[1]?.();
  await expect(dialog.getByText(/^Saved, but without what you have entered since then/)).toBeVisible();
  await expect(dialog.getByRole('checkbox', { name: /inbox/i })).toBeChecked();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await isWaiting(3);
  // A space at the end is no other name.
  await name.fill('Gardens ');
  answers[2]?.();
  await expect(dialog).toHaveCount(0);
  await expect(notice(page, /Saved: \W*Gardens/)).toBeVisible();
  await expect(row(page, 'Gardens')).toBeVisible();
  expect(sent).toMatchObject([
    { method: 'POST', body: { name: 'Garden' } },
    { method: 'PATCH', body: { name: 'Gardens' } },
    { method: 'PATCH', body: { is_inbox_tag: true } },
  ]);
});

test('creates a tag from nothing but a name', async ({ page }) => {
  const sent: object[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && request.url().endsWith('/api/tags/'))
      sent.push(request.postDataJSON());
  });
  await page.goto('attributes/tags');
  await button(page, 'New tag').click();
  const dialog = page.getByRole('dialog', { name: 'New tag' });
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await expect(name).toBeFocused();
  await expect(dialog.getByRole('button', { name: 'Create' })).toHaveAttribute('aria-disabled', 'true');
  await name.fill('Garden');
  await name.press('Enter');
  await expect(notice(page, /Created: \W*Garden/)).toBeVisible();
  await expect(row(page, 'Garden')).toBeVisible();
  await expect(button(page, 'New tag')).toBeFocused();
  expect(sent).toEqual([
    {
      name: 'Garden',
      color: expect.stringMatching(/^#[\da-f]{6}$/),
      parent: null,
      is_inbox_tag: false,
      matching_algorithm: 6,
      match: '',
      is_insensitive: true,
      owner: 1,
    },
  ]);
});

test('closes with Escape and not with a click beside it', async ({ page }) => {
  await page.goto('attributes/tags');
  const opener = button(page, /^Edit \W*Car/);
  await opener.click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await expect(dialog.getByRole('button', { name: /^Copy the ID \W*5/ })).toBeVisible();
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await name.fill('Vehicle');
  await page.mouse.click(5, 400);
  await expect(name).toHaveValue('Vehicle');
  await expect(name).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(opener).toBeFocused();
  // The next opening begins with what the server has.
  await opener.click();
  await expect(name).toHaveValue('Car');
});

test('leaves an old name with a space at its end alone', async ({ page }) => {
  const id = await create(page, 'tags', { name: 'Old one ' });
  await page.goto('attributes/tags?name=Old');
  await button(page, /^Edit \W*Old one/).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await dialog.getByRole('checkbox', { name: /inbox/i }).focus();
  await page.keyboard.press('Space');
  const change = page.waitForRequest((request) => request.method() === 'PATCH');
  await dialog.getByRole('button', { name: 'Save' }).click();
  expect((await change).postDataJSON()).toEqual({ is_inbox_tag: true, expected: { is_inbox_tag: false } });
  await expect(dialog).toHaveCount(0);
  expect(await stored(page, 'tags', id)).toMatchObject({ name: 'Old one ', is_inbox_tag: true });
});

test('sends only what the user has changed', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('attributes/tags');
  await row(page, 'Car').getByRole('button', { name: 'Car', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await dialog.getByRole('checkbox', { name: 'Inbox tag' }).press('Space');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(notice(page, /Saved: \W*Car/)).toBeVisible();
  expect(changes).toEqual([{ is_inbox_tag: true, expected: { is_inbox_tag: false } }]);
});

test('offers no tag below as the parent, and shows the names above', async ({ page }) => {
  await page.goto('attributes/tags');
  await button(page, /^Edit \W*Kitchen/).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  const parent = dialog.getByRole('combobox', { name: 'Parent' });
  await expect(parent).toHaveValue('Flat');
  await parent.press('ArrowDown');
  await expect(page.getByRole('option', { name: 'Flat' })).toBeVisible();
  await expect(page.getByRole('option', { name: /Kitchen|Appliances/ })).toHaveCount(0);
  await parent.fill('Appliances');
  await parent.press('Enter');
  await expect(parent).toHaveAccessibleDescription(/This name is not in the list\.$/);
  await parent.press('Tab');
  await expect(parent).toHaveAttribute('aria-expanded', 'false');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByText(/^Nothing was saved\. Something in this form/)).toBeVisible();
});

test('makes one entry from two presses on a slow server', async ({ page }) => {
  let count = 0;
  let answer = () => {};
  const waiting = new Promise<void>((resolve) => {
    answer = resolve;
  });
  await page.route('**/api/correspondents/', async (route) => {
    if (route.request().method() !== 'POST') return route.fallback();
    count += 1;
    await waiting;
    await route.fallback();
  });
  await page.goto('attributes/correspondents');
  await button(page, 'New correspondent').click();
  const dialog = page.getByRole('dialog', { name: 'New correspondent' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Office');
  await dialog.getByRole('button', { name: 'Create' }).dblclick();
  await expect(dialog.getByRole('button', { name: 'Saving' })).toHaveAttribute('aria-disabled', 'true');
  await dialog.getByRole('textbox', { name: 'Name' }).press('Enter');
  answer();
  await expect(row(page, 'Office')).toHaveCount(1);
  expect(count).toBe(1);
});

test('shows what somebody else has saved meanwhile, and the user decides', async ({ page }) => {
  await page.goto('attributes/tags');
  await button(page, /^Edit \W*Car/).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  const name = dialog.getByRole('textbox', { name: 'Name' });
  await name.fill('Vehicle');
  await change(page, 'tags', 5, { name: 'Automobile', is_inbox_tag: true });
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.getByText(/^Somebody else has changed this entry/)).toBeVisible();
  await expect(dialog.getByText(/^\W*Name\W*Automobile/)).toBeVisible();
  // The other change does not touch an entry of this user, so it only appears.
  await expect(dialog.getByRole('checkbox', { name: 'Inbox tag' })).toBeChecked();
  expect((await stored(page, 'tags', 5)).name).toBe('Automobile');
  await dialog.getByRole('button', { name: 'Keep my entry' }).click();
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(row(page, 'Vehicle')).toBeVisible();
  expect(await stored(page, 'tags', 5)).toMatchObject({ name: 'Vehicle', is_inbox_tag: true });
});

test.describe('a change between reading and saving', () => {
  test.use({ expectedMessages: [/404|409/] });

  test('keeps the typed name after a change between reading and saving', async ({ page }) => {
    await page.goto('attributes/tags');
    await button(page, /^Edit \W*Car/).click();
    const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
    const name = dialog.getByRole('textbox', { name: 'Name' });
    await name.fill('Vehicle');
    let needsChange = true;
    await page.route('**/api/tags/5/', async (route) => {
      if (needsChange && route.request().method() === 'PATCH') {
        needsChange = false;
        await change(page, 'tags', 5, { name: 'Automobile', is_inbox_tag: true });
      }
      await route.fallback();
    });
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(dialog.getByText(/^Somebody else has changed this entry/)).toBeVisible();
    expect((await stored(page, 'tags', 5)).name).toBe('Automobile');
    await expect(name).toHaveValue('Vehicle');
    await expect(dialog.getByRole('checkbox', { name: 'Inbox tag' })).toBeChecked();
    await dialog.getByRole('button', { name: 'Keep my entry' }).click();
    await dialog.getByRole('button', { name: 'Save' }).click();
    await expect(row(page, 'Vehicle')).toBeVisible();
  });
});

test('changes the entry of somebody else without its owner and its access', async ({ page }) => {
  const id = await create(page, 'tags', { name: 'Shared', owner: 2 });
  const given = { view: { users: [4], groups: [1] }, change: { users: [3], groups: [] } };
  await change(page, 'tags', id, { set_permissions: given });
  await asUser(page, { id: 3, permissions: ['view_uisettings', 'view_tag', 'change_tag', 'delete_tag'] });
  const changes = sentChanges(page);
  await page.goto('attributes/tags');
  await button(page, /^Edit \W*Shared/).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Shared work');
  await expect(dialog.getByText('Owner and access')).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(row(page, 'Shared work')).toBeVisible();
  expect(changes).toEqual([{ name: 'Shared work', expected: { name: 'Shared' } }]);
  expect(await stored(page, 'tags', id)).toMatchObject({ owner: 2, permissions: given });
});

test('gives an entry an owner and shares it', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('attributes/tags');
  await button(page, /^Edit \W*Car/).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await dialog.getByText('Owner and access').click();
  const group = dialog.getByRole('group', { name: 'Who may change it' });
  await group.getByRole('combobox', { name: 'Groups' }).fill('Family');
  await group.getByRole('combobox', { name: 'Groups' }).press('Enter');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(notice(page, /Saved: \W*Car/)).toBeVisible();
  expect(changes).toEqual([
    {
      set_permissions: { change: { groups: [2] } },
      expected: { set_permissions: { change: { groups: [] } } },
    },
  ]);
});

test('gives a document a new tag without saving the document', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('documents/12/details');
  await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
  await button(page, 'New tag').click();
  const dialog = page.getByRole('dialog', { name: 'New tag' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Garden');
  await dialog.getByRole('combobox', { name: 'Parent' }).fill('House');
  await dialog.getByRole('combobox', { name: 'Parent' }).press('Enter');
  await dialog.getByRole('button', { name: 'Create' }).click();
  await expect(dialog).toHaveCount(0);
  const chosen = page.getByRole('grid', { name: 'Tags' });
  await expect(chosen.getByRole('row', { name: 'Garden' })).toBeVisible();
  await expect(chosen.getByRole('row', { name: 'House' })).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Another title');
  expect(changes).toEqual([]);
});

test('shows the template of each storage path, sorts by it, and leaves it out on a phone', async ({
  page,
}) => {
  const first = await create(page, 'storage_paths', { name: 'Zoo', path: 'animals/{{ title }}' });
  await create(page, 'storage_paths', { name: 'Attic', path: 'old/{{ title }}' });
  await page.goto('attributes/storagepaths');
  await expect(row(page, 'Zoo').getByText('animals/{{ title }}')).toBeVisible();
  expect(await names(page)).toEqual(['Attic', 'By year', 'House', 'Zoo']);
  await page.getByRole('columnheader', { name: 'Template' }).click();
  await expect(page).toHaveURL(/\?sort=path$/);
  await expect.poll(() => names(page)).toEqual(['By year', 'Zoo', 'House', 'Attic']);

  await page.request.patch('api/documents/12/', { data: { storage_path: first } });
  await page.reload();
  await row(page, 'Zoo')
    .getByRole('link', { name: /^Show \W*1\W* document with \W*Zoo/ })
    .click();
  await expect(page).toHaveURL(new RegExp(`documents\\?storage_path__id__in=${first}$`));

  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('attributes/storagepaths');
  await expect(row(page, 'Zoo')).toBeVisible();
  await expect(page.getByText('animals/{{ title }}')).toHaveCount(0);
});

test('deletes several storage paths, and says that the files move', async ({ page }) => {
  await create(page, 'storage_paths', { name: 'Attic', path: 'old/{{ title }}' });
  const sent = manyChanges(page);
  await page.goto('attributes/storagepaths');
  await choose(page, 'Attic');
  await choose(page, 'House');
  await deleteButton(page).click();
  await expect(question(page)).toContainText(/2\W* storage paths go away\./);
  await expect(question(page)).toContainText('their files move to the default place');
  await question(page).getByRole('button', { name: 'Delete' }).click();
  await expect(notice(page, /2\W* storage paths deleted/)).toBeVisible();
  expect(await names(page)).toEqual(['By year']);
  expect(sent.map(({ operation, objects }) => [operation, objects.length])).toEqual([['delete', 2]]);
});

test.describe('with a template that the server refuses', () => {
  test.use({ expectedMessages: [/400/] });

  test('tries a template with a document before it saves', async ({ page }) => {
    const changes = sentChanges(page);
    await page.goto('attributes/storagepaths');
    await button(page, 'New storage path').click();
    const dialog = page.getByRole('dialog', { name: 'New storage path' });
    const template = dialog.getByRole('textbox', { name: 'Template' });
    const document = dialog.getByRole('combobox', { name: 'Try it with a document' });
    const result = dialog.getByRole('status').first();
    await dialog.getByRole('textbox', { name: 'Name' }).fill('Archive');
    await expect(dialog.getByRole('button', { name: 'Create' })).toBeDisabled();
    await template.fill('all/{{ title }}');

    await document.fill('note 7');
    await page.getByRole('option', { name: 'Delivery note 7' }).click();
    await expect(document).toHaveValue('Delivery note 7');
    await expect(result).toHaveText('all/Delivery note 7.pdf');
    // The choice stays when the user leaves the field, and another template needs no new choice.
    await template.fill('{{ created_year }}/{{ title }}');
    await expect(result).toHaveText(/^\d{4}\/Delivery note 7\.pdf$/);
    await expect(document).toHaveValue('Delivery note 7');

    await template.fill('{{ bad');
    await expect(result).toHaveText(/^This template has a mistake/);
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(template).toHaveAccessibleDescription(/This template has a mistake\.$/);
    await expect(template).toHaveAttribute('aria-invalid', 'true');
    await template.fill('  all/{{ title }}\n');
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(notice(page, /Created: \W*Archive/)).toBeVisible();
    await expect(row(page, 'Archive').getByText('all/{{ title }}')).toBeVisible();
    expect(changes).toEqual([]);
  });
});

test('sends only the template that the user has changed', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('attributes/storagepaths');
  await row(page, 'House').getByRole('button', { name: 'House', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the storage path' });
  const template = dialog.getByRole('textbox', { name: 'Template' });
  await expect(template).toHaveValue('house/{{ title }}');
  await expect(template).toHaveAccessibleDescription(/the files of the documents move\.$/);
  await template.fill('home/{{ title }}');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(notice(page, /Saved: \W*House/)).toBeVisible();
  expect(changes).toEqual([{ path: 'home/{{ title }}' }]);
});

test('saves nothing when the user presses Enter in the field for the document', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('attributes/storagepaths');
  await row(page, 'House').getByRole('button', { name: 'House', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the storage path' });
  await dialog.getByRole('textbox', { name: 'Template' }).fill('home/{{ title }}');
  const document = dialog.getByRole('combobox', { name: 'Try it with a document' });
  const result = dialog.getByRole('status').first();
  // Before there is a choice, too.
  await document.press('Enter');
  await document.fill('Delivery note 7');
  await expect(page.getByRole('option', { name: 'Delivery note 7' })).toBeVisible();
  await document.press('Enter');
  await expect(document).toHaveValue('Delivery note 7');
  await expect(result).toHaveText('home/Delivery note 7.pdf');
  await document.press('Enter');
  await document.press('Enter');
  // A saved template would close the dialog, and the name of the path sends the form.
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Home');
  await expect(dialog).toBeVisible();
  expect(changes).toEqual([]);
  await dialog.getByRole('textbox', { name: 'Name' }).press('Enter');
  await expect(notice(page, /Saved: \W*Home/)).toBeVisible();
  expect(changes).toEqual([{ name: 'Home', path: 'home/{{ title }}' }]);
});

test('offers no document to a user who may not see documents', async ({ page }) => {
  const permissions = ['view_uisettings', 'view_storagepath', 'add_storagepath'];
  await asUser(page, { permissions });
  await page.goto('attributes/storagepaths');
  await button(page, 'New storage path').click();
  const dialog = page.getByRole('dialog', { name: 'New storage path' });
  await expect(dialog.getByRole('textbox', { name: 'Template' })).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: 'Try it with a document' })).toHaveCount(0);
});

test('creates a storage path for a name that no path has, without saving the document', async ({ page }) => {
  const changes = sentChanges(page);
  await page.goto('documents/12/details');
  const field = page.getByRole('combobox', { name: 'Storage path' });
  await field.fill('Contracts');
  await field.press('Tab');
  await button(page, /^Create “\W*Contracts/).click();
  const dialog = page.getByRole('dialog', { name: 'New storage path' });
  await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Contracts');
  await dialog.getByRole('textbox', { name: 'Template' }).fill('contracts/{{ title }}');
  await dialog.getByRole('button', { name: 'Create' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(field).toHaveValue('Contracts');
  expect(changes).toEqual([]);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect.poll(() => changes.length).toBe(1);
  expect(changes[0]).toMatchObject({ storage_path: 3 });
});

test('has all functions of a row on a phone too', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await page.goto('attributes/tags');
  const actions = button(page, /^Actions for \W*Car/);
  await actions.click();
  await page.getByRole('menuitem', { name: 'Edit' }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Vehicle');
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(row(page, 'Vehicle')).toBeVisible();
  await button(page, /^Actions for \W*Vehicle/).click();
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  await question(page).getByRole('button', { name: 'Delete' }).click();
  await expect(row(page, 'Vehicle')).toHaveCount(0);
});

test('works with the keyboard alone', async ({ page }) => {
  await page.goto('attributes/tags');
  await row(page, 'Car').focus();
  // From the first row up to the titles, and there to the number of documents.
  await page.keyboard.press('ArrowUp');
  const title = page.getByRole('columnheader', { name: 'Documents' });
  for (let step = 0; step < 6 && !(await title.evaluate((one) => one === document.activeElement)); step += 1)
    await page.keyboard.press('ArrowRight');
  await expect(title).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(title).toHaveAttribute('aria-sort', 'ascending');

  await row(page, 'Flat').focus();
  await page.keyboard.press('Space');
  await expect(line(page, /1\W* of \W*12\W* selected/)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(line(page, /^\W*12\W* tags$/)).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(button(page, /^Delete \W*Flat/)).toBeFocused();
  await page.keyboard.press('Enter');
  await question(page).getByRole('button', { name: 'Delete' }).press('Enter');
  await expect(row(page, 'Flat')).toHaveCount(0);
  await expect(line(page, /^\W*9\W* tags$/)).toBeVisible();
});

test('goes back to the same list with its filter', async ({ page }) => {
  await page.goto('attributes/tags');
  await page.getByRole('searchbox', { name: 'Name contains' }).fill('tax');
  await expect(line(page, /^\W*2\W* tags$/)).toBeVisible();
  await row(page, 'Tax 2025').getByRole('link').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Documents' })).toBeVisible();
  await page.goBack();
  await expect(line(page, /^\W*2\W* tags$/)).toBeVisible();
  await expect(page.getByRole('searchbox', { name: 'Name contains' })).toHaveValue('tax');
  // The key for all rows of a list belongs to the table.
  await row(page, 'Tax 2025').focus();
  await page.keyboard.press(`${await modKey(page)}+a`);
  await expect(line(page, /2\W* of \W*2\W* selected/)).toBeVisible();
});

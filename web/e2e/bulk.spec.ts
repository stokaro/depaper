import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import {
  asUser,
  documentCount,
  expect,
  liveAddress,
  muchLater,
  ownArchive,
  shownDocuments,
  test,
  withoutLiveConnection,
} from './test.ts';

type Document = components['schemas']['Document'];
type BulkChange = components['schemas']['BulkEditDocumentsRequest'];

/** Documents without tags, values and an owner. */
const plain = [101, 102, 103];
const listOf = (ids: readonly number[]) => `documents?id__in=${ids.join()}`;
const sixty = Array.from({ length: 60 }, (_, index) => index + 1);

const bar = (page: Page) => page.getByRole('region', { name: 'Change the selected documents' });
const action = (page: Page, name: string) => bar(page).getByRole('button', { name, exact: true });
const accessEntry = (page: Page) => page.getByRole('menuitem', { name: 'Owner and access' });
async function openAccess(page: Page): Promise<void> {
  await action(page, 'Actions').click();
  await accessEntry(page).click();
}
const menu = (page: Page) => page.getByRole('dialog', { name: /^Change for the selected documents/ });
const entry = (page: Page, name: string) => menu(page).getByRole('option', { name });
const apply = (page: Page) => menu(page).getByRole('button', { name: 'Apply' });
const question = (page: Page, count: number) =>
  page.getByRole('alertdialog', { name: new RegExp(`^Change \\W*${count}\\W* documents?\\?$`) });
const confirm = (dialog: Locator) => dialog.getByRole('button', { name: 'Change' }).click();
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const done = (page: Page, count: number) =>
  notice(page, new RegExp(`change of \\W*${count}\\W* documents? is done`));
const row = (page: Page, id: number) => page.locator(`[data-document="${id}"]`);
/** A place in a row or a card where no control is. */
const free = { position: { x: 3, y: 12 } };

const stored = async (page: Page, id: number): Promise<Document> =>
  (await page.request.get(`api/documents/${id}/?full_perms=true`)).json();
const patch = async (page: Page, id: number, data: object) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
/** The ID of a label by its name. */
const idOf = async (page: Page, resource: string, name: string): Promise<number> => {
  const { results } = await (await page.request.get(`api/${resource}/?page_size=1000`)).json();
  return results.find((one: { name: string }) => one.name === name).id;
};

/** The bodies of the requests that change many documents. */
function bulkChanges(page: Page): BulkChange[] {
  const sent: BulkChange[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/api/documents/bulk_edit/')) sent.push(request.postDataJSON());
  });
  return sent;
}

/** Chooses the documents of the page with `p`, or the whole list with `a`. The search does not have the focus then. */
async function choose(page: Page, key: 'p' | 'a'): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press(key);
}

/** Opens a list, and selects the documents of the first page or all of them. */
async function open(page: Page, ids: readonly number[], key: 'p' | 'a' = 'p'): Promise<BulkChange[]> {
  const sent = bulkChanges(page);
  await page.goto(listOf(ids));
  await expect(page.locator('[data-document]')).toHaveCount(Math.min(ids.length, 50));
  await choose(page, key);
  await expect(documentCount(page)).toHaveText(/selected$/);
  await expect(bar(page)).toBeVisible();
  return sent;
}

test.beforeEach(({ page }) => ownArchive(page));

test('a tag that some documents have goes to all, and the other tags stay', async ({ page }) => {
  const [car, school] = [await idOf(page, 'tags', 'Car'), await idOf(page, 'tags', 'School')];
  await patch(page, 101, { tags: [car] });
  await patch(page, 102, { tags: [school] });
  const sent = await open(page, plain);
  await action(page, 'Tags').click();
  // The entries of the selection come first.
  await expect(menu(page).getByRole('option')).toContainText(['Car', 'School']);
  await expect(entry(page, 'Car')).toContainText('only some of the selected documents');
  await expect(entry(page, 'Car')).toHaveAttribute('aria-selected', 'false');
  await expect(apply(page)).toBeDisabled();
  await entry(page, 'Car').click();
  await expect(entry(page, 'Car')).toHaveAttribute('aria-selected', 'true');
  await expect(entry(page, 'Car')).toContainText('add');
  // The second click removes it, and the third one is the way back.
  await entry(page, 'Car').click();
  await expect(entry(page, 'Car')).toContainText('remove');
  await entry(page, 'Car').click();
  await expect(apply(page)).toBeDisabled();
  await entry(page, 'Car').click();
  await apply(page).click();
  await expect(question(page, 3)).toContainText('This tag is added: \u2068Car\u2069');
  expect(sent).toEqual([]);
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  await expect(question(page, 3)).toHaveCount(0);
  expect(sent).toEqual([
    {
      documents: expect.arrayContaining(plain),
      method: 'modify_tags',
      parameters: { add_tags: [car], remove_tags: [] },
      from_webui: true,
    },
  ]);
  expect((await stored(page, 101)).tags).toEqual([car]);
  expect((await stored(page, 102)).tags.toSorted()).toEqual([car, school].toSorted());
  expect((await stored(page, 103)).tags).toEqual([car]);
  // The list has the new values, and the selection is still there.
  await expect(row(page, 103)).toContainText('Car');
  await expect(documentCount(page)).toHaveText(/3.*selected$/);
  await expect(action(page, 'Tags')).toBeFocused();
});

test('a closed menu changes nothing, and forgets the choice', async ({ page }) => {
  const sent = await open(page, plain);
  await action(page, 'Tags').click();
  await entry(page, 'Car').click();
  await expect(apply(page)).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(menu(page)).toHaveCount(0);
  await action(page, 'Tags').click();
  await expect(entry(page, 'Car')).toHaveAttribute('aria-selected', 'false');
  await entry(page, 'Car').click();
  await menu(page).getByRole('button', { name: 'Reset' }).click();
  await expect(entry(page, 'Car')).toHaveAttribute('aria-selected', 'false');
  await expect(apply(page)).toBeDisabled();
  expect(sent).toEqual([]);
});

test('a tag brings the ones above it, and the menu says so before', async ({ page }) => {
  const ids = await Promise.all(['Flat', 'Kitchen', 'Appliances'].map((name) => idOf(page, 'tags', name)));
  const sent = await open(page, plain);
  await action(page, 'Tags').click();
  await entry(page, 'Appliances').click();
  for (const name of ['Flat', 'Kitchen', 'Appliances']) await expect(entry(page, name)).toContainText('add');
  await apply(page).click();
  await expect(question(page, 3)).toContainText('Appliances, Flat, Kitchen');
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  expect(sent[0]?.parameters).toEqual({ add_tags: [ids[2]], remove_tags: [] });
  expect((await stored(page, 101)).tags.toSorted()).toEqual(ids.toSorted());
});

test('the whole list without one document gets a type', async ({ page }) => {
  const sent = await open(page, sixty, 'a');
  const [left] = await shownDocuments(page);
  if (left === undefined) throw new Error('The list is empty');
  const before = (await stored(page, left)).document_type;
  await row(page, left).click(free);
  await expect(documentCount(page)).toHaveText(/59.*selected$/);
  const manual = await idOf(page, 'document_types', 'Manual');
  await action(page, 'Document type').click();
  await entry(page, 'Manual').click();
  await apply(page).click();
  await expect(question(page, 59)).toContainText(
    'New value for \u2068Document type\u2069: \u2068Manual\u2069',
  );
  await confirm(question(page, 59));
  await expect(done(page, 59)).toBeVisible();
  expect(sent).toEqual([
    {
      // Each one has its number in the request, so no other document can come in between.
      documents: expect.arrayContaining(sixty.filter((id) => id !== left)),
      method: 'set_document_type',
      parameters: { document_type: manual },
      from_webui: true,
    },
  ]);
  const { count } = await (
    await page.request.get(`api/documents/?id__in=${sixty.join()}&document_type__id__in=${manual}`)
  ).json();
  expect(count).toBe(before === manual ? 60 : 59);
  expect((await stored(page, left)).document_type).toBe(before);
});

test('a second click on the correspondent of all takes it away', async ({ page }) => {
  const bank = await idOf(page, 'correspondents', 'Fjord Bank');
  for (const id of plain) await patch(page, id, { correspondent: bank });
  const sent = await open(page, plain);
  await action(page, 'Correspondent').click();
  await expect(entry(page, 'Fjord Bank')).toHaveAttribute('aria-selected', 'true');
  await entry(page, 'Fjord Bank').click();
  await expect(entry(page, 'Fjord Bank')).toContainText('remove');
  await expect(entry(page, 'No correspondent')).toHaveAttribute('aria-selected', 'true');
  // Only one can be chosen.
  await entry(page, 'Kestrel Motors').click();
  const list = menu(page).getByRole('listbox');
  await list.evaluate((element) => element.scrollTo(0, 0));
  await expect(entry(page, 'No correspondent')).toHaveAttribute('aria-selected', 'false');
  await entry(page, 'No correspondent').click();
  await expect(entry(page, 'Fjord Bank')).toContainText('remove');
  await apply(page).click();
  await expect(question(page, 3)).toContainText('the present value is removed');
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  expect(sent[0]).toMatchObject({ method: 'set_correspondent', parameters: { correspondent: null } });
  expect((await stored(page, 102)).correspondent).toBeNull();
});

test('a storage path is set too', async ({ page }) => {
  const path = await idOf(page, 'storage_paths', 'House');
  await open(page, plain);
  await action(page, 'Storage path').click();
  await entry(page, 'House').click();
  await apply(page).click();
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  expect((await stored(page, 101)).storage_path).toBe(path);
});

test('custom fields get one value each, and lose the old ones', async ({ page }) => {
  const [reading, remarks, number] = await Promise.all(
    ['Meter reading', 'Remarks', 'Contract number'].map((name) => idOf(page, 'custom_fields', name)),
  );
  await patch(page, 101, {
    custom_fields: [
      { field: reading, value: 5 },
      { field: number, value: 'K-1' },
    ],
  });
  const sent = await open(page, [101, 102]);
  await action(page, 'Custom fields').click();
  await entry(page, 'Meter reading').click();
  await expect(entry(page, 'Meter reading')).toContainText('new value');
  await entry(page, 'Remarks').click();
  await expect(entry(page, 'Remarks')).toContainText('add');
  // The first click would write a new value.
  await entry(page, 'Contract number').click();
  await entry(page, 'Contract number').click();
  await expect(entry(page, 'Contract number')).toContainText('remove');
  await apply(page).click();
  const values = page.getByRole('dialog', { name: /^Change \W*2\W* documents\?$/ });
  await expect(values).toContainText('is removed with its values: \u2068Contract number\u2069');
  const field = values.getByRole('textbox', { name: 'Meter reading' });
  await field.fill('seven');
  await confirm(values);
  await expect(values).toContainText('Nothing was sent');
  expect(sent).toEqual([]);
  await field.fill('7');
  await confirm(values);
  await expect(done(page, 2)).toBeVisible();
  expect(sent[0]).toMatchObject({
    method: 'modify_custom_fields',
    parameters: {
      add_custom_fields: { [String(reading)]: 7, [String(remarks)]: null },
      remove_custom_fields: [number],
    },
  });
  for (const id of [101, 102]) {
    const { custom_fields: fields } = await stored(page, id);
    expect(fields).toHaveLength(2);
    expect(fields).toEqual(
      expect.arrayContaining([
        { field: reading, value: 7 },
        { field: remarks, value: null },
      ]),
    );
  }
});

test('custom fields of all types can be set', async ({ page }) => {
  const { results } = await (await page.request.get('api/custom_fields/?page_size=100')).json();
  const sent = await open(page, [101, 102]);
  await action(page, 'Custom fields').click();
  const names: string[] = results.map(({ name }: { name: string }) => name);
  expect(names).toHaveLength(10);
  for (const name of names) await entry(page, name).click();
  await apply(page).click();
  const values = page.getByRole('dialog', { name: /^Change \W*2\W* documents\?$/ });
  const field = (name: string) => values.getByRole('textbox', { name, exact: true });
  await field('Contract number').fill('K-1');
  await field('Remarks').fill('Two\nlines');
  await field('Website').fill('https://example.test/contract');
  await field('Valid until').fill('12/31/2030');
  await values.getByRole('checkbox', { name: 'Checked' }).press('Space');
  await field('Meter reading').fill('48211');
  await field('Floor area').fill('12.75');
  await field('Amount').fill('99.9');
  await values.getByRole('combobox', { name: 'Payment' }).fill('Paid');
  await page.getByRole('option', { name: 'Paid' }).click();
  const target = await stored(page, 3);
  await values.getByRole('combobox', { name: 'Belongs to' }).fill(target.title);
  await page.getByRole('option', { name: target.title, exact: true }).first().click();
  await page.keyboard.press('Escape');
  await confirm(values);
  await expect(done(page, 2)).toBeVisible();
  const ids = new Map(results.map(({ id, name }: { id: number; name: string }) => [name, id]));
  const added = sent[0]?.parameters?.add_custom_fields as Record<string, unknown>;
  const value = (name: string) => added[String(ids.get(name))];
  expect(names.map((name) => [name, value(name)]).filter(([name]) => name !== 'Belongs to')).toEqual(
    expect.arrayContaining([
      ['Contract number', 'K-1'],
      ['Remarks', 'Two\nlines'],
      ['Website', 'https://example.test/contract'],
      ['Valid until', '2030-12-31'],
      ['Checked', true],
      ['Meter reading', 48211],
      ['Floor area', 12.75],
      ['Amount', 'EUR99.90'],
      ['Payment', 'payment-2'],
    ]),
  );
  expect(value('Belongs to')).toHaveLength(1);
});

test('the access is added to the present one, or takes its place', async ({ page }) => {
  await patch(page, 101, {
    set_permissions: { view: { users: [3], groups: [] }, change: { users: [], groups: [] } },
  });
  await patch(page, 102, { owner: 1 });
  const sent = await open(page, [101, 102]);
  const access = page.getByRole('dialog', { name: /^Owner and access of/ });
  const viewers = access
    .getByRole('group', { name: 'Who may see it' })
    .getByRole('combobox', { name: 'Users' });
  const share = async (user: string, isMerged: boolean) => {
    await openAccess(page);
    await viewers.fill(user);
    await page.getByRole('option', { name: new RegExp(user) }).click();
    await page.keyboard.press('Escape');
    if (isMerged) {
      await access.getByRole('combobox', { name: 'Owner' }).fill('Clara');
      await page.getByRole('option', { name: /Clara/ }).click();
    } else {
      await access.getByRole('checkbox', { name: /^Keep the present access/ }).press('Space');
      await expect(access).toContainText('takes the present entries away');
      await access.getByRole('combobox', { name: 'Owner' }).fill('Anna');
      await page.getByRole('option', { name: /Anna/ }).click();
    }
    await access.getByRole('button', { name: 'Save' }).click();
    await expect(access).toHaveCount(0);
    await expect(done(page, 2)).toBeVisible();
    await page.getByRole('button', { name: 'Close' }).first().click();
  };
  await share('bert', true);
  expect(sent[0]).toMatchObject({ method: 'set_permissions', parameters: { merge: true, owner: 3 } });
  let [one, other] = [await stored(page, 101), await stored(page, 102)];
  expect(one.permissions?.view?.users?.toSorted()).toEqual([2, 3]);
  expect(other.permissions?.view?.users).toEqual([2]);
  // Only the document without an owner has got the new one.
  expect([one.owner, other.owner]).toEqual([3, 1]);
  await share('Clara', false);
  [one, other] = [await stored(page, 101), await stored(page, 102)];
  expect([one, other].map(({ permissions }) => permissions?.view?.users)).toEqual([[3], [3]]);
  expect([one.owner, other.owner]).toEqual([1, 1]);
});

test('who may not see the users and groups learns that all of them lose the access', async ({ page }) => {
  await patch(page, 101, {
    owner: 1,
    set_permissions: { view: { users: [3], groups: [] }, change: { users: [], groups: [] } },
  });
  await asUser(page, { permissions: ['view_document', 'change_document', 'view_tag'] });
  const sent = await open(page, [101, 102]);
  await openAccess(page);
  const access = page.getByRole('dialog', { name: /^Owner and access of/ });
  const lost = access.getByRole('alert').filter({ hasText: /^All users and groups .* now lose it/ });
  await expect(access).toContainText('The present ones keep their access.');
  await expect(lost).toHaveCount(0);
  await access.getByRole('checkbox', { name: /^Keep the present access/ }).press('Space');
  await expect(lost).toBeVisible();
  await expect(access).toContainText('You may not see the lists of users and groups.');
  await expect(access).not.toContainText('keep their access');
  await access.getByRole('button', { name: 'Save' }).click();
  await expect(done(page, 2)).toBeVisible();
  expect(sent[0]?.parameters).toMatchObject({ merge: false });
  expect((await stored(page, 101)).permissions?.view?.users).toEqual([]);
});

test('the actions stand in the place of the filters', async ({ page }) => {
  await page.goto(listOf(sixty));
  await expect(page.locator('[data-document]')).toHaveCount(50);
  const [first] = await shownDocuments(page);
  if (first === undefined) throw new Error('The list is empty');
  const filters = page.getByRole('region', { name: 'Filters' });
  for (const width of [1440, 1100, 820, 390, 320]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(filters).toBeVisible();
    const before = await row(page, first).boundingBox();
    await row(page, first).click(free);
    await expect(bar(page)).toBeVisible();
    await expect(filters).toHaveCount(0);
    expect(await row(page, first).boundingBox()).toEqual(before);
    // All buttons are in the window.
    const right = await bar(page).evaluate((element) =>
      Math.max(...[...element.querySelectorAll('button')].map((one) => one.getBoundingClientRect().right)),
    );
    expect(right).toBeLessThanOrEqual(width);
    await bar(page).getByRole('button', { name: 'Remove the selection' }).click();
    await expect(filters).toBeVisible();
    await expect(bar(page)).toHaveCount(0);
  }
});

test('the keys of the filters open the menus for the selected documents', async ({ page }) => {
  await open(page, plain);
  for (const [key, name] of [
    ['t', 'Tags'],
    ['y', 'Correspondent'],
    ['u', 'Document type'],
    ['i', 'Storage path'],
  ] as const) {
    await page.keyboard.press(key);
    await expect(
      page.getByRole('dialog', { name: `Change for the selected documents: \u2068${name}\u2069` }),
    ).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(menu(page)).toHaveCount(0);
  }
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog')).toContainText(
    '\u2068Tags\u2069: filter the list, or change the selected documents',
  );
});

test('documents that lose the tag of the filter leave the selection', async ({ page }) => {
  const car = await idOf(page, 'tags', 'Car');
  const ids = [101, 102, 103, 104];
  for (const id of ids) await patch(page, id, { tags: [car] });
  await page.goto(`documents?tags__id__all=${car}&id__in=${ids.join()}`);
  await expect(page.locator('[data-document]')).toHaveCount(4);
  await choose(page, 'a');
  await expect(documentCount(page)).toHaveText(/4.*of.*4.*selected$/);
  for (const id of ids.slice(0, 2)) await patch(page, id, { tags: [] });
  await page.reload();
  await expect(page.locator('[data-document]')).toHaveCount(2);
  await choose(page, 'a');
  // Now with a change from here: one of the two is taken out before.
  await row(page, 103).click(free);
  await action(page, 'Tags').click();
  await entry(page, 'Car').click();
  await apply(page).click();
  await confirm(question(page, 1));
  await expect(done(page, 1)).toBeVisible();
  await expect(page.locator('[data-document]')).toHaveCount(1);
  await expect(documentCount(page)).toHaveText(/1.*with these filters$/);
  expect((await stored(page, 103)).tags).toEqual([car]);
});

test.describe('a list that is longer than one answer', () => {
  /** The page asks for 25,000 numbers at once. Here it gets 50, and the archive has 120 documents. */
  const inParts = (page: Page, more: (url: URL) => Promise<void> | void = () => {}) =>
    page.route(/\/api\/documents\/\?.*page_size=25000/, async (route) => {
      const url = new URL(route.request().url());
      url.searchParams.set('page_size', '50');
      await more(url);
      await route.continue({ url: url.href });
    });
  const numbers = (count: number) => Array.from({ length: count }, (_, index) => index + 1);

  test('changes every document of it', async ({ page }) => {
    await inParts(page);
    const manual = await idOf(page, 'document_types', 'Manual');
    await open(page, numbers(120), 'a');
    await action(page, 'Document type').click();
    await entry(page, 'Manual').click();
    await apply(page).click();
    await expect(question(page, 120).getByRole('button', { name: 'Change' })).toBeEnabled();
    await confirm(question(page, 120));
    await expect(done(page, 120)).toBeVisible();
    const { count } = await (
      await page.request.get(`api/documents/?id__in=${numbers(120)}&document_type__id__in=${manual}`)
    ).json();
    expect(count).toBe(120);
  });

  test('changes nothing while it never stands still', async ({ page }) => {
    // Each second page has another number of documents than the first one.
    let left = 120;
    await inParts(page, (url) => {
      if (url.searchParams.get('page') === '1') return;
      left -= 1;
      url.searchParams.set('id__in', numbers(left).join());
    });
    const sent = await open(page, numbers(120), 'a');
    await action(page, 'Document type').click();
    await entry(page, 'Manual').click();
    await apply(page).click();
    await expect(question(page, 120)).toContainText(
      'Nothing has changed yet, because the list changes while Depaper reads it.',
    );
    await expect(question(page, 120).getByRole('button', { name: 'Change' })).toBeDisabled();
    expect(sent).toEqual([]);
  });

  test.describe('and too large for a proxy', () => {
    test.use({ expectedMessages: [/status of 413/] });

    test('says that nothing was changed, and why', async ({ page }) => {
      await page.route('**/api/documents/bulk_edit/', (route) =>
        route.fulfill({ status: 413, contentType: 'text/html', body: '<html>413</html>' }),
      );
      await open(page, plain, 'a');
      await action(page, 'Document type').click();
      await entry(page, 'Manual').click();
      await apply(page).click();
      await confirm(question(page, 3));
      await expect(question(page, 3)).toContainText(
        /a proxy in front of it, takes in one request\. Nothing was changed/,
      );
      await expect(question(page, 3)).not.toContainText('did not answer');
    });
  });
});

test.describe('a list that changes meanwhile', () => {
  test('is named before the first click, and the second look is a short one', async ({ page }) => {
    const school = await idOf(page, 'tags', 'School');
    const car = await idOf(page, 'tags', 'Car');
    for (const id of plain) await patch(page, id, { tags: [school], title: `Delivery ${id}` });
    await withoutLiveConnection(page);
    const asked: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('page_size=25000') && request.url().endsWith('fields=id'))
        asked.push(request.url());
    });
    const sent = bulkChanges(page);
    await page.goto(`documents?tags__id__all=${school}&title_search=delivery`);
    await expect(page.locator('[data-document]')).toHaveCount(3);
    await choose(page, 'a');
    // The page has not heard of these two.
    await patch(page, 101, { tags: [] });
    await patch(page, 104, { tags: [school], title: 'Delivery of the newest one' });
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await expect(question(page, 3)).toContainText('The list has changed since you saw it.');
    await expect(question(page, 3)).toContainText(/New in the list: \W*Delivery of the newest one/);
    await expect(question(page, 3)).toContainText(/No longer in the list: \W*Delivery 101/);
    expect(asked).toHaveLength(1);
    await confirm(question(page, 3));
    await expect(done(page, 3)).toBeVisible();
    expect(asked).toHaveLength(1);
    expect(sent.map(({ documents }) => documents?.toSorted())).toEqual([[102, 103, 104]]);
    expect((await stored(page, 101)).tags).not.toContain(car);
  });

  test('another number of documents is a new question', async ({ page }) => {
    const car = await idOf(page, 'tags', 'Car');
    const school = await idOf(page, 'tags', 'School');
    for (const id of plain) await patch(page, id, { tags: [school] });
    const sent = bulkChanges(page);
    await page.goto(`documents?tags__id__all=${school}&title_search=delivery`);
    await expect(page.locator('[data-document]')).toHaveCount(3);
    await choose(page, 'a');
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    // The question is about the documents that are in the list now.
    await expect(question(page, 3).getByRole('button', { name: 'Change' })).toBeEnabled();
    await patch(page, 104, { tags: [school], title: 'Delivery of the newest one' });
    await confirm(question(page, 3));
    await expect(question(page, 4)).toContainText('Nothing has changed yet');
    await expect(question(page, 4)).toContainText(/New in the list: \W*Delivery of the newest one/);
    await expect(question(page, 4)).toBeFocused();
    expect((await stored(page, 101)).tags).toEqual([school]);
    await confirm(question(page, 4));
    await expect(done(page, 4)).toBeVisible();
    expect(sent.map(({ documents }) => documents?.toSorted())).toEqual([[...plain, 104]]);
    for (const id of [...plain, 104]) expect((await stored(page, id)).tags).toContain(car);
  });
});

test.describe('the present state of the documents', () => {
  test.use({ expectedMessages: [/503|409/] });
  const states = '**/api/documents/selection_data/';
  const uncounted = 'Nothing can be applied before Depaper knows';

  /** Lets the questions about the selection fail or wait until the test calls the result. */
  async function hold(page: Page, how: 'slow' | 'failed'): Promise<() => void> {
    let release = () => {};
    let isHeld = true;
    const isFree = new Promise<void>((done) => {
      release = () => {
        isHeld = false;
        done();
      };
    });
    await page.route(states, async (route) => {
      if (isHeld && how === 'failed')
        return route.fulfill({ status: 503, headers: muchLater, json: { detail: 'Later.' } });
      await isFree;
      return route.continue();
    });
    return release;
  }

  /** Somebody else changes the tags, and all pages hear of it. */
  async function byOther(page: Page, documents: number[], add_tags: number[], remove_tags: number[] = []) {
    const data = { documents, method: 'modify_tags', parameters: { add_tags, remove_tags } };
    expect((await page.request.post('api/documents/bulk_edit/', { data })).ok()).toBe(true);
  }

  /** Three documents have the tag of the filter and `Car`, and the menu has the removal of `Car`. */
  async function planRemoval(page: Page) {
    const [car, school] = [await idOf(page, 'tags', 'Car'), await idOf(page, 'tags', 'School')];
    for (const id of plain) await patch(page, id, { tags: [car, school] });
    const sent = bulkChanges(page);
    await page.goto(`documents?tags__id__all=${school}&title_search=delivery`);
    await expect(page.locator('[data-document]')).toHaveCount(3);
    await choose(page, 'p');
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await expect(entry(page, 'Car')).toContainText('remove');
    return { car, school, sent };
  }

  test('did not load: nothing is applied, and the choice stays', async ({ page }) => {
    const { car, school, sent } = await planRemoval(page);
    const free = await hold(page, 'failed');
    // Somebody else takes a document out of the filter, so the selection is another one.
    await byOther(page, [103], [], [school]);
    await expect(menu(page)).toContainText(uncounted);
    await expect(menu(page)).not.toContainText('Loading');
    await expect(documentCount(page)).toHaveText(/2.*selected$/);
    await expect(apply(page)).toBeDisabled();
    await apply(page).click({ force: true });
    await expect(page.getByRole('alertdialog', { name: /^Change/ })).toHaveCount(0);
    free();
    await menu(page).getByRole('button', { name: 'Try again' }).click();
    await expect(entry(page, 'Car')).toContainText('remove');
    await apply(page).click();
    await expect(question(page, 2)).toContainText('This tag is removed: \u2068Car\u2069');
    expect(sent).toEqual([]);
    await confirm(question(page, 2));
    await expect(done(page, 2)).toBeVisible();
    expect((await stored(page, 103)).tags).toEqual([car]);
    expect((await stored(page, 101)).tags).not.toContain(car);
  });

  test('is slow: the question waits for it', async ({ page }) => {
    const { school, sent } = await planRemoval(page);
    const free = await hold(page, 'slow');
    await byOther(page, [103], [], [school]);
    await expect(documentCount(page)).toHaveText(/2.*selected$/);
    await expect(menu(page)).toContainText('Loading');
    await expect(apply(page)).toBeDisabled();
    free();
    await expect(entry(page, 'Car')).toContainText('remove');
    await apply(page).click();
    await expect(question(page, 2)).toContainText('This tag is removed: \u2068Car\u2069');
    expect(sent).toEqual([]);
  });

  test('is on its way again: a click on "Apply" waits, and names the tags of this moment', async ({
    page,
  }) => {
    const [flat, kitchen] = [await idOf(page, 'tags', 'Flat'), await idOf(page, 'tags', 'Kitchen')];
    for (const id of plain) await patch(page, id, { tags: [flat] });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Flat').click();
    const free = await hold(page, 'slow');
    const asked = page.waitForRequest(states);
    // It is below the tag that goes away, so it goes too.
    await byOther(page, [102], [kitchen]);
    await asked;
    await apply(page).click();
    await expect(menu(page)).toContainText('Depaper is still looking');
    await expect(page.getByRole('alertdialog', { name: /^Change/ })).toHaveCount(0);
    free();
    await expect(question(page, 3)).toContainText('Flat, Kitchen');
  });

  test('has no tag below the removed one: the question names it all the same', async ({ page }) => {
    const flat = await idOf(page, 'tags', 'Flat');
    for (const id of plain) await patch(page, id, { tags: [flat] });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Flat').click();
    await apply(page).click();
    await expect(question(page, 3)).toContainText('This tag is removed: \u2068Flat\u2069');
    await expect(question(page, 3)).toContainText(
      /These tags lie below and are removed too, from each document that has one of them: \W*Appliances, Kitchen/,
    );
    await expect(question(page, 3)).not.toContainText('may not see');
  });

  test('can have a tag that the user may not see, and the question says so', async ({ page }) => {
    await asUser(page, { is_superuser: false });
    const car = await idOf(page, 'tags', 'Car');
    for (const id of plain) await patch(page, id, { tags: [car] });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await expect(question(page, 3)).toContainText(
      'If a document would lose a tag you cannot see, the change stops for all documents.',
    );
  });

  /** Somebody else puts a tag below another one. No message tells an open page. */
  const move = async (page: Page, tag: number, parent: number) =>
    expect((await page.request.patch(`api/tags/${tag}/`, { data: { parent } })).ok()).toBe(true);

  /** The menu has the removal of `Flat`, and all documents have `Car` too, which lies somewhere else. */
  async function planFlat(page: Page) {
    const [car, flat] = [await idOf(page, 'tags', 'Car'), await idOf(page, 'tags', 'Flat')];
    for (const id of plain) await patch(page, id, { tags: [car, flat] });
    const sent = await open(page, plain);
    const asked = page.waitForResponse('**/api/tags/*');
    await action(page, 'Tags').click();
    await asked;
    await entry(page, 'Flat').click();
    return { car, flat, sent };
  }

  for (const place of ['menu', 'question'])
    test(`has another tag below the removed one since the ${place} is open: the user reads it`, async ({
      page,
    }) => {
      const { car, flat, sent } = await planFlat(page);
      if (place === 'menu') await move(page, car, flat);
      await apply(page).click();
      await expect(question(page, 3)).toContainText('This tag is removed: \u2068Flat\u2069');
      if (place === 'question') await move(page, car, flat);
      await confirm(question(page, 3));
      await expect(question(page, 3)).toContainText('Nothing has changed yet. In the meantime, somebody has');
      await expect(question(page, 3)).toContainText('These tags are removed: \u2068Car, Flat\u2069');
      // A second Enter must not send it unread.
      await expect(question(page, 3)).toBeFocused();
      expect(sent).toEqual([]);
      await confirm(question(page, 3));
      await expect(done(page, 3)).toBeVisible();
      expect(sent).toHaveLength(1);
      expect((await stored(page, 101)).tags).toEqual([]);
    });

  test('checks the confirmed removals again when a tag moves during the bulk edit', async ({ page }) => {
    const { car, flat } = await planFlat(page);
    const below = [await idOf(page, 'tags', 'Kitchen'), await idOf(page, 'tags', 'Appliances')];
    await apply(page).click();
    const sent: number[][] = [];
    await page.route('**/api/documents/bulk_edit/', async (route) => {
      sent.push(route.request().postDataJSON().parameters.expected_removed_tags);
      if (sent.length !== 1) return route.fallback();
      await move(page, car, flat);
      await route.fulfill({ status: 409, json: { detail: 'The tags changed.' } });
    });
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('These tags are removed: \u2068Car, Flat\u2069');
    await expect(question(page, 3)).toBeFocused();
    expect(sent).toHaveLength(1);
    expect(new Set(sent[0])).toEqual(new Set([flat, ...below]));
    await confirm(question(page, 3));
    await expect(done(page, 3)).toBeVisible();
    expect(sent).toHaveLength(2);
    expect(new Set(sent[1])).toEqual(new Set([car, flat, ...below]));
    expect((await stored(page, 101)).tags).toEqual([]);
  });

  test('stops asking when a refused removal has no new names to confirm', async ({ page }) => {
    await planFlat(page);
    await apply(page).click();
    await page.route('**/api/documents/bulk_edit/', (route) =>
      route.fulfill({ status: 409, json: { detail: 'The tags changed.' } }),
    );
    const dialog = question(page, 3);
    await confirm(dialog);
    await expect(dialog).toContainText('a tag that is missing from this list');
    await expect(dialog.getByRole('button', { name: 'Change', exact: true })).toBeDisabled();
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toHaveCount(0);
  });

  test('reports a failed count after a refused removal as an unsent change', async ({ page }) => {
    const { car, flat } = await planFlat(page);
    await apply(page).click();
    await page.route('**/api/documents/bulk_edit/', async (route) => {
      await move(page, car, flat);
      await page.route(states, (read) => read.fulfill({ status: 503, json: { detail: 'Later.' } }));
      await route.fulfill({ status: 409, json: { detail: 'The tags changed.' } });
    });
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('Nothing has changed yet, because the server');
  });

  test('has another tag below the removed one, and the dialog is closed: the notice asks for nothing', async ({
    page,
  }) => {
    const { car, flat, sent } = await planFlat(page);
    await apply(page).click();
    await expect(question(page, 3)).toBeVisible();
    let release = () => {};
    const isFree = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/tags/*', async (route) => {
      await isFree;
      await route.continue();
    });
    await move(page, car, flat);
    await confirm(question(page, 3));
    await question(page, 3).getByRole('button', { name: 'Cancel' }).click();
    release();
    const failed = notice(page, /^The change of \W*3\W* documents has failed\. Nothing was changed\./);
    await failed.getByText('Details').click();
    await expect(failed).toContainText('so other tags would change now');
    await expect(failed).not.toContainText('once more');
    expect(sent).toEqual([]);
  });

  test('has a new tag below the removed one since the question is open: a superuser reads it too', async ({
    page,
  }) => {
    const { flat, sent } = await planFlat(page);
    await apply(page).click();
    await expect(question(page, 3)).toBeVisible();
    const data = { name: 'Balcony', parent: flat };
    const balcony = (await (await page.request.post('api/tags/', { data })).json()).id;
    await patch(page, 102, { tags: [flat, balcony] });
    await page.waitForTimeout(1000);
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('These tags are removed: \u2068Balcony, Flat\u2069');
    expect(sent).toEqual([]);
    expect((await stored(page, 102)).tags).toContain(balcony);
  });

  test('has another tag below the removed one, and the user wants no question: this is one', async ({
    page,
  }) => {
    await asUser(page, { settings: { bulk_edit: { confirmation_dialogs: false } } });
    const { car, flat, sent } = await planFlat(page);
    await move(page, car, flat);
    await apply(page).click();
    await expect(question(page, 3)).toContainText('These tags are removed: \u2068Car, Flat\u2069');
    expect(sent).toEqual([]);
    await question(page, 3).getByRole('button', { name: 'Cancel' }).click();
    expect((await stored(page, 101)).tags).toEqual([car, flat]);
  });

  test('has tags that do not load: nothing is sent, and it works again', async ({ page }) => {
    const { sent } = await planFlat(page);
    await apply(page).click();
    await page.route('**/api/tags/*', (route) => route.fulfill({ status: 503, json: { detail: 'Later.' } }));
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('Nothing has changed yet, because the tags did not load');
    expect(sent).toEqual([]);
    await page.unroute('**/api/tags/*');
    await confirm(question(page, 3));
    await expect(done(page, 3)).toBeVisible();
    expect(sent).toHaveLength(1);
  });

  test('has very many tags below the removed one: ten have their names, and the buttons stay in sight', async ({
    page,
  }) => {
    const top = (await (await page.request.post('api/tags/', { data: { name: 'Many' } })).json()).id;
    const below: number[] = [];
    for (let index = 0; index < 120; index += 1) {
      const data = { name: `Entry ${String(index).padStart(3, '0')}`, parent: top };
      below.push((await (await page.request.post('api/tags/', { data })).json()).id);
    }
    for (const id of plain) await patch(page, id, { tags: [top, ...below.slice(0, 60)] });
    await open(page, plain);
    await action(page, 'Tags').click();
    await menu(page).getByRole('searchbox').fill('Many');
    await entry(page, 'Many').first().click();
    await apply(page).click();
    const dialog = question(page, 3);
    // The tag that the user has clicked is one of the ten.
    await expect(dialog).toContainText(/Entry 008, Many\W* and \W*51\W* more/);
    await expect(dialog).toContainText(/Entry 069\W* and \W*50\W* more/);
    await expect(dialog.getByRole('button', { name: 'Change' })).toBeInViewport({ ratio: 1 });
    await expect(dialog.getByText(/Entry 059/)).toBeHidden();
    await dialog.getByText('All names').click();
    await expect(dialog.getByText(/Entry 059/)).toBeVisible();
    await expect(dialog.getByText(/Entry 119/)).toBeVisible();
  });

  test('can make the change needless: then there is no question', async ({ page }) => {
    const car = await idOf(page, 'tags', 'Car');
    const sent = await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await byOther(page, plain, [car]);
    await expect(entry(page, 'Car')).not.toContainText('add');
    await apply(page).click();
    await expect(notice(page, /^There is nothing to change/)).toBeVisible();
    await expect(menu(page)).toHaveCount(0);
    await expect(page.getByRole('alertdialog', { name: /^Change/ })).toHaveCount(0);
    expect(sent).toEqual([]);
  });

  test('is in the question also after another number of documents', async ({ page }) => {
    const names = ['Flat', 'Kitchen', 'School'];
    const [flat, kitchen, school] = await Promise.all(names.map((name) => idOf(page, 'tags', name)));
    for (const id of plain) await patch(page, id, { tags: [flat, school] });
    await page.goto(`documents?tags__id__all=${school}&title_search=delivery`);
    await expect(page.locator('[data-document]')).toHaveCount(3);
    await choose(page, 'a');
    await action(page, 'Tags').click();
    await entry(page, 'Flat').click();
    await apply(page).click();
    await expect(question(page, 3)).toContainText('This tag is removed');
    await expect(question(page, 3).getByRole('button', { name: 'Change' })).toBeEnabled();
    await patch(page, 104, { tags: [flat, kitchen, school] });
    await confirm(question(page, 3));
    await expect(question(page, 4)).toContainText('Flat, Kitchen');
  });

  test('did not load for a menu that applies when it closes', async ({ page }) => {
    await asUser(page, { settings: { bulk_edit: { confirmation_dialogs: false, apply_on_close: true } } });
    const { car, school, sent } = await planRemoval(page);
    const free = await hold(page, 'failed');
    await byOther(page, [103], [], [school]);
    await expect(menu(page)).toContainText(uncounted);
    await page.keyboard.press('Escape');
    // It stays once, with the choice and the reason.
    await expect(menu(page)).toContainText(uncounted);
    await page.keyboard.press('Escape');
    await expect(menu(page)).toHaveCount(0);
    await expect(notice(page, /^Nothing was changed\./)).toBeVisible();
    free();
    expect(sent).toEqual([]);
    expect((await stored(page, 101)).tags).toContain(car);
  });
});

test.describe('a server that is away', () => {
  test.use({ expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|access control/] });

  test('leaves the question open, and it works again', async ({ page }) => {
    const sent = await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await page.route('**/api/documents/bulk_edit/', (route) => route.abort());
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('The server did not answer. Look at the list');
    // A second Enter must not send it again unread.
    await expect(question(page, 3)).toBeFocused();
    await page.unroute('**/api/documents/bulk_edit/');
    await confirm(question(page, 3));
    await expect(done(page, 3)).toBeVisible();
    expect(sent).toHaveLength(2);
    expect((await stored(page, 101)).tags).toHaveLength(1);
  });
});

test.describe('an answer that is lost', () => {
  test.use({
    expectedMessages: [/409|Failed to load|Failed to fetch|Load failed|NetworkError|access control/],
  });

  test('does not hide that the change can be made already', async ({ page }) => {
    const school = await idOf(page, 'tags', 'School');
    for (const id of plain) await patch(page, id, { tags: [school] });
    await page.goto(`documents?tags__id__all=${school}&title_search=delivery`);
    await expect(page.locator('[data-document]')).toHaveCount(3);
    await choose(page, 'a');
    await action(page, 'Tags').click();
    await entry(page, 'School').click();
    await apply(page).click();
    await page.route('**/api/documents/bulk_edit/', async (route) => {
      await route.fetch();
      await route.abort();
    });
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('Look at the list to see whether it has changed');
    await expect.poll(async () => (await stored(page, 101)).tags).toEqual([]);
    await page.unroute('**/api/documents/bulk_edit/');
    // The three documents have left the list, and another one is there now.
    await patch(page, 104, { tags: [school] });
    await confirm(question(page, 3));
    await expect(question(page, 1)).toContainText('it may have made the change already');
    await expect(question(page, 1)).not.toContainText('Nothing has changed yet');
    await patch(page, 104, { tags: [] });
    await confirm(question(page, 1));
    await expect(notice(page, /^There is nothing to change/)).toBeVisible();
    await expect(page.getByRole('alertdialog', { name: /^Change/ })).toHaveCount(0);
  });

  test('is not forgotten when the tags are other ones or do not load', async ({ page }) => {
    const [car, flat] = [await idOf(page, 'tags', 'Car'), await idOf(page, 'tags', 'Flat')];
    for (const id of plain) await patch(page, id, { tags: [car, flat] });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Flat').click();
    await apply(page).click();
    await page.route('**/api/documents/bulk_edit/', (route) => route.abort());
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('Look at the list to see whether it has changed');
    await page.route('**/api/tags/*', (route) => route.abort());
    const failed = page.waitForEvent('requestfailed', (one) => one.url().includes('/api/tags/'));
    await confirm(question(page, 3));
    await failed;
    await expect(question(page, 3).getByRole('button', { name: 'Change' })).toBeEnabled();
    await expect(question(page, 3)).toContainText('Look at the list to see whether it has changed');
    await expect(question(page, 3)).not.toContainText('Nothing has changed yet');
    await page.unroute('**/api/tags/*');
    expect((await page.request.patch(`api/tags/${car}/`, { data: { parent: flat } })).ok()).toBe(true);
    await confirm(question(page, 3));
    await expect(question(page, 3)).toContainText('it may have made the change already');
    await expect(question(page, 3)).toContainText('Car, Flat');
    await expect(question(page, 3)).not.toContainText('Nothing has changed yet');
  });
});

test.describe('a double click', () => {
  /** The second press of two has the time that it should have, because a busy computer makes the pause longer. */
  test.beforeEach(({ page }) =>
    page.addInitScript(() => {
      let first = 0;
      const setTime = (event: Event) => {
        const { pause } = document.documentElement.dataset;
        if (pause && first) Object.defineProperty(event, 'timeStamp', { value: first + Number(pause) });
        first = pause && !first ? event.timeStamp : 0;
      };
      addEventListener('pointerdown', setTime, { capture: true });
    }),
  );

  /** Two clicks at the middle of a button, with this pause in milliseconds between them. */
  async function clickTwice(page: Page, button: Locator, pause: number): Promise<void> {
    const box = await button.boundingBox();
    if (!box) throw new Error('The button is not there');
    await page.evaluate((pause) => {
      document.documentElement.dataset.pause = String(pause);
    }, pause);
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.up();
    await page.waitForTimeout(Math.min(pause, 500));
    await page.mouse.down({ clickCount: 2 });
    await page.mouse.up({ clickCount: 2 });
    await page.evaluate(() => {
      delete document.documentElement.dataset.pause;
    });
  }

  // The browser can still count a double click after a slow redraw.
  for (const pause of [1, 90, 450, 700])
    test(`with ${pause} milliseconds loses neither the choice nor the selection`, async ({ page }) => {
      const sent = await open(page, sixty);
      await action(page, 'Tags').click();
      await entry(page, 'Car').click();
      await clickTwice(page, apply(page), pause);
      await expect(question(page, 50)).toContainText('This tag is added: \u2068Car\u2069');
      expect(sent).toEqual([]);
      await clickTwice(page, question(page, 50).getByRole('button', { name: 'Change' }), pause);
      await expect(done(page, 50)).toBeVisible();
      await expect(question(page, 50)).toHaveCount(0);
      await expect(documentCount(page)).toHaveText(/50.*selected$/);
      await expect(page).toHaveURL(/\/documents\?/);
      expect(sent).toHaveLength(1);
    });

  test('without a question changes the documents once', async ({ page }) => {
    await asUser(page, { settings: { bulk_edit: { confirmation_dialogs: false } } });
    const sent = await open(page, sixty);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await clickTwice(page, apply(page), 90);
    await expect(done(page, 50)).toBeVisible();
    await expect(documentCount(page)).toHaveText(/50.*selected$/);
    expect(sent).toHaveLength(1);
  });

  test('on an action leaves its dialog open', async ({ page }) => {
    await open(page, sixty);
    await page.getByRole('button', { name: 'Actions', exact: true }).click();
    await clickTwice(page, page.getByRole('menuitem', { name: 'Turn the pages' }), 90);
    const turning = page.getByRole('dialog', { name: /^Turn the pages of/ });
    await expect(turning.getByRole('button', { name: 'Turn right' })).toBeVisible();
    // After the time of a double click, the same place counts again. It is beside the dialog, so it closes it.
    await page.waitForTimeout(600);
    await page.mouse.down();
    await page.mouse.up();
    await expect(turning).toHaveCount(0);
  });

  test('is over after a while, and the next click counts', async ({ page }) => {
    await open(page, sixty);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    // The question is open, and the second click is beside it.
    await clickTwice(page, apply(page), 60_000);
    await expect(question(page, 50)).toHaveCount(0);
    await expect(documentCount(page)).toHaveText(/50.*selected$/);
  });

  test('on "Cancel" keeps the selection', async ({ page }) => {
    await open(page, sixty);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await clickTwice(page, question(page, 50).getByRole('button', { name: 'Cancel' }), 90);
    await expect(question(page, 50)).toHaveCount(0);
    await expect(documentCount(page)).toHaveText(/50.*selected$/);
  });
});

test.describe('a refusal', () => {
  test.use({ expectedMessages: [/403/] });
  const rights = ['view_document', 'change_document', 'view_tag', 'view_correspondent', 'view_user'];

  test('for a document that the page does not know has its reason in the dialog', async ({ page }) => {
    // Another page of the list has it, and it belongs to somebody else.
    await asUser(page, { permissions: rights });
    await patchAsAdministrator(page, 60, {
      owner: 2,
      created: '1990-01-01',
      set_permissions: { view: { users: [1], groups: [] }, change: { users: [], groups: [] } },
    });
    await patchAsAdministrator(page, 61, { owner: null });
    const own = sixty.filter((id) => id % 7 !== 0 && id !== 60);
    for (const id of [101, 102, 103, 104, 105, 106, 107]) own.push(id);
    const sent = await open(page, [...own, 60], 'a');
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    const dialog = page.getByRole('alertdialog', { name: /^Change/ });
    await confirm(dialog);
    await expect(dialog).toContainText('You do not have the right to do this.');
    await expect(dialog).toContainText('Nothing was changed.');
    expect(sent).toHaveLength(1);
  });

  test('that the page knows is in the menu, and the dialog does not open', async ({ page }) => {
    await patch(page, 102, { owner: 2, set_permissions: { view: { users: [1] }, change: { users: [1] } } });
    await asUser(page, { permissions: rights });
    await open(page, plain);
    // The tags can change, but only the owner shares a document.
    await action(page, 'Actions').click();
    await expect(
      page.getByText(/belongs to somebody else. Only the owner can change its access/),
    ).toBeVisible();
    await expect(accessEntry(page)).toHaveAttribute('aria-disabled', 'true');
    // Playwright waits for an entry that is not disabled.
    await accessEntry(page).click({ force: true });
    await expect(page.getByRole('dialog', { name: /^Owner and access/ })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await action(page, 'Tags').click();
    await expect(menu(page)).toBeVisible();
    // The menus that need another right are not there.
    await page.keyboard.press('Escape');
    await expect(action(page, 'Document type')).toHaveCount(0);
    await expect(action(page, 'Custom fields')).toHaveCount(0);
  });
});

/** The rights of the page are in a cookie, and a request without it is one of the administrator. */
async function patchAsAdministrator(page: Page, id: number, data: object): Promise<void> {
  const cookies = await page.context().cookies();
  const rights = cookies.filter(({ name }) => name === 'test_rights');
  await page.context().clearCookies({ name: 'test_rights' });
  await patch(page, id, data);
  await page.context().addCookies(rights);
}

test.describe('the work of the server', () => {
  /** The archive has 120 documents, and a change of more than 100 takes its time. */
  const changeAll = async (page: Page, tag = 'Car') => {
    await page.goto('documents');
    await expect(page.locator('[data-document]')).toHaveCount(50);
    await choose(page, 'a');
    await action(page, 'Tags').click();
    await entry(page, tag).click();
    await apply(page).click();
    await confirm(question(page, 120));
  };
  const waiting = (page: Page) => notice(page, /still has to change/);

  test('that takes long has a notice, and the result takes its place', async ({ page }) => {
    await changeAll(page);
    await expect(waiting(page)).toBeVisible();
    await expect(done(page, 120)).toHaveCount(0);
    await expect(done(page, 120)).toBeVisible();
    await expect(waiting(page)).toHaveCount(0);
    await page.getByRole('button', { name: /^Notifications/ }).click();
    await expect(page.getByRole('dialog', { name: /^Notifications/ })).toContainText('is done');
  });

  test('goes on for two changes at once', async ({ page }) => {
    // The test decides when the page hears about the ends. Otherwise the first one could come too early.
    const ends: (() => void)[] = [];
    await page.routeWebSocket(liveAddress, (socket) => {
      socket.connectToServer().onMessage((message) => {
        const tell = () => socket.send(message);
        if (String(message).includes('bulk_operation_status')) ends.push(tell);
        else tell();
      });
    });
    await changeAll(page);
    await expect(waiting(page)).toHaveCount(1);
    await action(page, 'Tags').click();
    await entry(page, 'School').click();
    await apply(page).click();
    await confirm(question(page, 120));
    await expect(waiting(page)).toHaveCount(2);
    await expect.poll(() => ends.length).toBe(2);
    await expect(done(page, 120)).toHaveCount(0);
    for (const tell of ends) tell();
    await expect(done(page, 120)).toHaveCount(2);
    await expect(waiting(page)).toHaveCount(0);
  });

  test('can be done before the answer comes', async ({ page }) => {
    await page.route('**/api/documents/bulk_edit/', async (route) => {
      const answer = await route.fetch();
      await new Promise((ready) => setTimeout(ready, 1000));
      await route.fulfill({ response: answer });
    });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await confirm(question(page, 3));
    // Nobody can confirm twice.
    await expect(question(page, 3).getByRole('button', { name: 'Change' })).toBeDisabled();
    await expect(done(page, 3)).toBeVisible();
    await expect(waiting(page)).toHaveCount(0);
  });

  test('is asked for without the live connection', async ({ page }) => {
    await withoutLiveConnection(page);
    await changeAll(page);
    await expect(waiting(page)).toBeVisible();
    await expect(done(page, 120)).toBeVisible();
    await expect(row(page, 103).or(page.locator('[data-document]').first())).toContainText('Car');
  });

  test('that fails says why, and that nothing has changed', async ({ page }) => {
    await page.routeWebSocket(liveAddress, (socket) => {
      const server = socket.connectToServer();
      server.onMessage((message) => {
        const { type, data } = JSON.parse(String(message));
        const change = { ...data, status: 'failure', error: 'Document 7 is in the trash.' };
        socket.send(type === 'bulk_operation_status' ? JSON.stringify({ type, data: change }) : message);
      });
    });
    await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await confirm(question(page, 3));
    const failed = notice(page, /has failed\. Nothing was changed/);
    await expect(failed).toBeVisible();
    await failed.getByText('Details').click();
    await expect(failed).toContainText('Document 7 is in the trash.');
    await expect(failed.getByRole('link', { name: 'Tasks' })).toHaveAttribute(
      'href',
      /\/tasks\?task_id=[^&]+$/,
    );
    await expect(failed.getByRole('button', { name: /Copy:.*Details/ })).toBeVisible();
  });
});

test.describe('the preferences', () => {
  test('without a question, a change starts at once, and a failure opens the question', async ({ page }) => {
    await asUser(page, { settings: { bulk_edit: { confirmation_dialogs: false } } });
    const sent = await open(page, plain);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await apply(page).click();
    await expect(done(page, 3)).toBeVisible();
    await expect(question(page, 3)).toHaveCount(0);
    expect(sent).toHaveLength(1);
  });

  test('a change starts when its menu closes', async ({ page }) => {
    await asUser(page, { settings: { bulk_edit: { confirmation_dialogs: false, apply_on_close: true } } });
    const sent = await open(page, plain);
    await action(page, 'Tags').click();
    await page.keyboard.press('Escape');
    await expect(menu(page)).toHaveCount(0);
    await action(page, 'Tags').click();
    await entry(page, 'Car').click();
    await page.keyboard.press('Escape');
    await expect(done(page, 3)).toBeVisible();
    expect(sent).toHaveLength(1);
  });
});

test('a missing tag is created, and nothing of the choice is lost', async ({ page }) => {
  await open(page, plain);
  await action(page, 'Tags').click();
  await entry(page, 'Car').click();
  const search = menu(page).getByRole('searchbox');
  await search.fill('car');
  await expect(menu(page).getByRole('button', { name: /^Create/ })).toHaveCount(0);
  await search.fill('Holiday');
  await menu(page)
    .getByRole('button', { name: /^Create \W*Holiday/ })
    .click();
  const dialog = page.getByRole('dialog', { name: 'New tag' });
  await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Holiday');
  await dialog.getByRole('button', { name: 'Create' }).click();
  await expect(entry(page, 'Holiday')).toHaveAttribute('aria-selected', 'true');
  await expect(entry(page, 'Car')).toHaveAttribute('aria-selected', 'true');
  await expect(documentCount(page)).toHaveText(/3.*selected$/);
  await apply(page).click();
  await expect(question(page, 3)).toContainText('Car, Holiday');
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  expect((await stored(page, 101)).tags).toHaveLength(2);
});

test('a missing storage path is created, and it is the choice then', async ({ page }) => {
  await open(page, plain);
  await action(page, 'Storage path').click();
  await menu(page).getByRole('searchbox').fill('Holiday');
  await menu(page)
    .getByRole('button', { name: /^Create \W*Holiday/ })
    .click();
  const dialog = page.getByRole('dialog', { name: 'New storage path' });
  await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue('Holiday');
  await dialog.getByRole('textbox', { name: 'Template' }).fill('holiday/{{ title }}');
  await dialog.getByRole('button', { name: 'Create' }).click();
  await expect(entry(page, 'Holiday')).toHaveAttribute('aria-selected', 'true');
  await apply(page).click();
  await expect(question(page, 3)).toContainText('Holiday');
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  expect((await stored(page, 101)).storage_path).toBe(await idOf(page, 'storage_paths', 'Holiday'));
});

test('a missing custom field is created too', async ({ page }) => {
  await open(page, plain);
  await action(page, 'Custom fields').click();
  await menu(page).getByRole('searchbox').fill('Room');
  await menu(page)
    .getByRole('button', { name: /^Create \W*Room/ })
    .click();
  const dialog = page.getByRole('dialog', { name: 'New custom field' });
  // Without a new field, the menu is there again.
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(menu(page)).toBeVisible();
  await menu(page).getByRole('searchbox').fill('Room');
  await menu(page)
    .getByRole('button', { name: /^Create \W*Room/ })
    .click();
  await dialog.getByRole('button', { name: 'Create' }).click();
  await expect(entry(page, 'Room')).toContainText('add');
  await apply(page).click();
  const values = page.getByRole('dialog', { name: /^Change \W*3\W* documents\?$/ });
  await values.getByRole('textbox', { name: 'Room' }).fill('Attic');
  await confirm(values);
  await expect(done(page, 3)).toBeVisible();
  expect((await stored(page, 102)).custom_fields).toEqual([{ field: expect.any(Number), value: 'Attic' }]);
});

test('everything works with the keyboard only', async ({ page }) => {
  await open(page, plain);
  await page.keyboard.press('t');
  await expect(menu(page).getByRole('searchbox')).toBeFocused();
  await page.keyboard.type('school');
  await page.keyboard.press('Enter');
  await expect(menu(page).getByRole('searchbox')).toHaveValue('');
  await expect(entry(page, 'School')).toContainText('add');
  await page.keyboard.press('Tab');
  await expect(apply(page)).toBeFocused();
  await page.keyboard.press('Enter');
  // The dialog has the focus and not its button, so a second Enter confirms nothing.
  await expect(question(page, 3)).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(done(page, 3)).toBeVisible();
  await expect(action(page, 'Tags')).toBeFocused();
  // Without a selection the bar goes, and the focus is not lost.
  await bar(page).getByRole('button', { name: 'Remove the selection' }).focus();
  await page.keyboard.press('Enter');
  await expect(bar(page)).toHaveCount(0);
  await expect(page.locator('body')).not.toBeFocused();
});

test('a value that somebody else changes meanwhile stays', async ({ page }) => {
  await open(page, plain);
  await action(page, 'Tags').click();
  await entry(page, 'Car').click();
  await patch(page, 101, { title: 'A new title' });
  await apply(page).click();
  await confirm(question(page, 3));
  await expect(done(page, 3)).toBeVisible();
  const { title, tags } = await stored(page, 101);
  expect([title, tags.length]).toEqual(['A new title', 1]);
});

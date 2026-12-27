import type { Page, WebSocketRoute } from '@playwright/test';
import { asUser, expect, liveAddress, ownArchive, test, withoutLiveConnection } from './test.ts';

/** The first page after the sign-in, with the documents of the saved views (#153). */

const block = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const rows = (page: Page, name: string) => block(page, name).locator('[data-document]');
const documentsOf = (page: Page, name: string) =>
  rows(page, name).evaluateAll((all) => all.map((one) => Number(one.getAttribute('data-document'))));
const names = (page: Page) =>
  page.locator('section[data-view]').evaluateAll((all) => all.map((one) => one.getAttribute('aria-label')));

async function createView(page: Page, name: string, more: object = {}): Promise<number> {
  const data = { name, filter_rules: [], sort_field: 'created', sort_reverse: true, ...more };
  const answer = await page.request.post('api/saved_views/', { data });
  expect(answer.status()).toBe(201);
  return (await answer.json()).id;
}
const show = async (page: Page, ids: number[], more: object = {}) =>
  expect(
    (
      await page.request.post('api/ui_settings/', {
        data: { settings: { saved_views: { dashboard_views_visible_ids: ids, ...more } } },
      })
    ).ok(),
  ).toBe(true);
/** A tag on these documents, and a view with exactly them. */
async function createTagView(page: Page, name: string, documents: number[], more: object = {}) {
  const tag = (await (await page.request.post('api/tags/', { data: { name, matching_algorithm: 0 } })).json())
    .id;
  for (const id of documents) await page.request.patch(`api/documents/${id}/`, { data: { tags: [tag] } });
  const id = await createView(page, name, { filter_rules: [{ rule_type: 6, value: String(tag) }], ...more });
  return { tag, id };
}
const range = (from: number, count: number) => Array.from({ length: count }, (_, index) => from + index);

/** The questions of the blocks. The names of tags and of everything else have other addresses. */
const lists = /\/api\/documents\/\?.*truncate_content/;
function questions(page: Page): string[] {
  const asked: string[] = [];
  page.on('request', (request) => lists.test(request.url()) && asked.push(request.url()));
  return asked;
}
/** Messages of the server. This one does not send them after a change of a single document, as the real one does. */
async function messages(page: Page): Promise<(message: object) => void> {
  let current: WebSocketRoute | undefined;
  await page.routeWebSocket(liveAddress, (socket) => {
    socket.connectToServer();
    current = socket;
  });
  return (message) => current?.send(JSON.stringify(message));
}
const changed = { type: 'document_updated', data: { document_id: 101, modified: '2026-03-01T10:00:00Z' } };

test.beforeEach(({ page }) => ownArchive(page));

test('a view shows its number and its first documents, ten or as many as it says', async ({ page }) => {
  const { id } = await createTagView(page, 'Bills', range(101, 12));
  await show(page, [id]);
  await page.goto('dashboard');
  await expect(block(page, 'Bills')).toContainText(/12\W* documents/);
  await expect(rows(page, 'Bills')).toHaveCount(10);
  await expect(block(page, 'Bills').getByRole('columnheader')).toHaveText([
    'Actions',
    'Title',
    'Correspondent',
    'Date',
    'Tags',
  ]);
  await page.request.patch(`api/saved_views/${id}/`, { data: { page_size: 5, display_mode: 'smallCards' } });
  await page.reload();
  await expect(rows(page, 'Bills')).toHaveCount(5);
  await expect(block(page, 'Bills')).toContainText(/12\W* documents/);
  await expect(block(page, 'Bills').getByRole('columnheader')).toHaveCount(0);
  await block(page, 'Bills').getByRole('link', { name: 'Bills', exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/view/${id}$`));
});

test('a document opens with a click on its row, and "next" goes on in the view', async ({ page }) => {
  const { id } = await createTagView(page, 'Bills', range(101, 4));
  await show(page, [id]);
  await page.goto('dashboard');
  await expect(rows(page, 'Bills')).toHaveCount(4);
  const [, second, third] = await documentsOf(page, 'Bills');
  await rows(page, 'Bills')
    .nth(1)
    .click({ position: { x: 300, y: 4 } });
  await expect(page).toHaveURL(new RegExp(`/documents/${second}/details$`));
  await page.getByRole('button', { name: 'Next document' }).click();
  await expect(page).toHaveURL(new RegExp(`/documents/${third}/details$`));
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  // The view is as it was saved, so nobody asks about a change.
  await page.getByRole('navigation').getByRole('link', { name: 'Trash' }).click();
  await expect(page).toHaveURL(/\/trash$/);
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
});

test('a tag and a correspondent open the list with this filter alone', async ({ page }) => {
  const { id, tag } = await createTagView(page, 'Bills', [101]);
  const { results } = await (await page.request.get('api/correspondents/')).json();
  await page.request.patch('api/documents/101/', { data: { correspondent: results[0].id } });
  await show(page, [id]);
  await page.goto('dashboard');
  await rows(page, 'Bills')
    .first()
    .getByRole('button', { name: /^Bills$/ })
    .click();
  await expect(page).toHaveURL(new RegExp(`/documents\\?tags__id__all=${tag}$`));
  await page.goBack();
  await rows(page, 'Bills').first().getByRole('button', { name: results[0].name }).click();
  await expect(page).toHaveURL(new RegExp(`/documents\\?correspondent__id__in=${results[0].id}$`));
});

test('each row has the preview and the download', async ({ page }) => {
  await show(page, [await createView(page, 'Everything', { page_size: 2 })]);
  await page.goto('dashboard');
  const row = rows(page, 'Everything').first();
  const [file] = await Promise.all([
    page.waitForEvent('download'),
    row.getByRole('link', { name: /^Download/ }).click(),
  ]);
  expect(file.suggestedFilename()).not.toBe('');
  await expect(page).toHaveURL(/\/dashboard$/);
  await expect(row.getByRole('link', { name: /^Open the file of/ })).toBeVisible();
});

test('the blocks change their order by dragging and with buttons, for every browser of the user', async ({
  page,
}) => {
  const ids = [await createView(page, 'A', { page_size: 2 }), await createView(page, 'B', { page_size: 2 })];
  ids.push(await createView(page, 'C', { page_size: 2 }));
  await show(page, ids);
  await page.goto('dashboard');
  await expect.poll(() => names(page)).toEqual(['A', 'B', 'C']);
  const settings = async () =>
    (await (await page.request.get('api/ui_settings/')).json()).settings.saved_views
      .dashboard_views_sort_order;
  await block(page, 'B')
    .getByTitle(/^Move \W*B\W*$/)
    .dragTo(block(page, 'A'), { targetPosition: { x: 100, y: 4 } });
  await expect.poll(() => names(page)).toEqual(['B', 'A', 'C']);
  await expect.poll(settings).toEqual([ids[1], ids[0], ids[2]]);
  await block(page, 'A')
    .getByRole('button', { name: /^Move \W*A\W* down/ })
    .press('Enter');
  await expect.poll(() => names(page)).toEqual(['B', 'C', 'A']);
  await expect(page.getByRole('status').filter({ hasText: /A\W* is number \W*3\W* of \W*3/ })).toBeAttached();
  await expect.poll(settings).toEqual([ids[1], ids[2], ids[0]]);
  await page.reload();
  await expect.poll(() => names(page)).toEqual(['B', 'C', 'A']);
});

test.describe('a view that fails', () => {
  test.use({ expectedMessages: [/status of 500/] });

  test('says so in its own place, and the others are complete', async ({ page }) => {
    const bad = await createView(page, 'Bad', { filter_rules: [{ rule_type: 0, value: 'broken' }] });
    await show(page, [bad, await createView(page, 'Good', { page_size: 3 })]);
    let isBroken = true;
    await page.route(/=broken&/, (route) =>
      isBroken ? route.fulfill({ status: 500, json: { detail: 'No.' } }) : route.continue(),
    );
    await page.goto('dashboard');
    await expect(block(page, 'Bad')).toContainText('The documents of this view could not be loaded.');
    await expect(rows(page, 'Good')).toHaveCount(3);
    await expect(page.getByText('A part of this page does not load.')).toHaveCount(0);
    isBroken = false;
    await block(page, 'Bad').getByRole('button', { name: 'Try again' }).click();
    await expect(block(page, 'Bad')).toContainText('This view has no documents at the moment.');
  });
});

test('a view that needs long moves nothing, in the first visit and in the next one', async ({ page }) => {
  const slow = await createView(page, 'A slow one', { page_size: 7 });
  await show(page, [slow, await createView(page, 'B', { page_size: 3 }), await createView(page, 'C')]);
  let release = () => {};
  await page.route(/page_size=7&/, async (route) => {
    await new Promise<void>((done) => {
      release = done;
    });
    // Fewer documents than the view can have, so that the guess is wrong.
    const { count, results, ...more } = await (await route.fetch()).json();
    await route.fulfill({ json: { ...more, count: 2, results: results.slice(0, 2) } });
    void count;
  });
  const placeOf = async (name: string) => (await block(page, name).boundingBox())?.y;
  for (const visit of ['first', 'second']) {
    await page.goto('dashboard');
    await expect(rows(page, 'C')).toHaveCount(10);
    await expect(rows(page, 'B')).toHaveCount(3);
    await expect(block(page, 'A slow one')).toContainText('Loading');
    const before = [await placeOf('B'), await placeOf('C')];
    release();
    await expect(rows(page, 'A slow one'), visit).toHaveCount(2);
    await page.waitForTimeout(300);
    expect([await placeOf('B'), await placeOf('C')], visit).toEqual(before);
  }
  // The second visit knows how small the block is, and does not hold a large empty place.
  expect((await block(page, 'A slow one').boundingBox())?.height).toBeLessThan(160);
});

/** Notes in each frame whether a block has moved in which somebody can see documents or an error already. */
const watchMoves = (page: Page) =>
  page.addInitScript(() => {
    const places = new Map<string, number>();
    const moves: string[] = [];
    Object.assign(window, { moves });
    const look = () => {
      for (const block of document.querySelectorAll('section[data-view]')) {
        const content = block.querySelector('[data-document], [data-form] button');
        if (!content || getComputedStyle(content).visibility !== 'visible') continue;
        const name = block.getAttribute('aria-label') ?? '';
        const place = block.getBoundingClientRect().top;
        const before = places.get(name) ?? place;
        if (Math.abs(before - place) > 0.5) moves.push(`${name} from ${before} to ${place}`);
        places.set(name, place);
      }
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
const topsOf = (page: Page) =>
  page
    .locator('section[data-view]')
    .evaluateAll((all) => all.map((one) => Math.round(one.getBoundingClientRect().top)));
const movesOf = (page: Page) => page.evaluate(() => (window as unknown as { moves: string[] }).moves);
const later = (time: number) => new Promise((done) => setTimeout(done, time));
/** The lists of the names that a block shows. */
const nameLists = /\/api\/(tags|correspondents|document_types|storage_paths|users)\/\?/;

/** Six views in all three forms. Each one has another number of documents, so its question can be found. */
async function sixViews(page: Page): Promise<string[]> {
  const forms = ['table', 'smallCards', 'largeCards', 'table', 'smallCards', 'table'];
  const ids = [];
  for (const [index, display_mode] of forms.entries()) {
    const documents = range(101 + index * 3, 3);
    const more = { display_mode, page_size: 2 + index };
    ids.push((await createTagView(page, `View ${index}`, documents, more)).id);
  }
  await show(page, ids);
  return forms.map((_, index) => `View ${index}`);
}

for (const [between, namesAfter] of [
  [15, 400],
  [60, 0],
  // Longer than a block waits for them.
  [60, 2500],
] as const)
  test(`no block moves when each comes ${between} ms after the one above, and the names ${namesAfter} ms later`, async ({
    page,
  }) => {
    const views = await sixViews(page);
    await watchMoves(page);
    await page.route(lists, async (route) => {
      const size = Number(new URL(route.request().url()).searchParams.get('page_size'));
      const answer = await route.fetch();
      await later(300 + (size - 2) * between);
      await route.fulfill({ response: answer });
    });
    await page.route(nameLists, async (route) => {
      await later(300 + namesAfter);
      await route.continue();
    });
    for (const visit of ['first', 'second']) {
      await page.goto('dashboard');
      await expect(page.locator('section[data-view]')).toHaveCount(views.length);
      const waiting = await topsOf(page);
      for (const name of views) await expect(rows(page, name).first(), visit).toBeVisible();
      // The names are in all of them in the end.
      for (const name of views) await expect(rows(page, name).first(), visit).toContainText(name);
      await page.waitForTimeout(200);
      expect(await movesOf(page), visit).toEqual([]);
      // The second visit knows all heights, so not even the empty blocks move.
      if (visit === 'second') expect(await topsOf(page)).toEqual(waiting);
    }
  });

test.describe('without the names, and with a view that fails', () => {
  test.use({ expectedMessages: [/status of 500/] });

  test('the others stay in their places, and the message is below them', async ({ page }) => {
    const views = await sixViews(page);
    await watchMoves(page);
    await page.route(/page_size=7&/, (route) => route.fulfill({ status: 500, json: {} }));
    await page.route(/page_size=2&/, async (route) => {
      await later(8000);
      await route.continue();
    });
    await page.route(/\/api\/tags\/\?/, (route) => route.fulfill({ status: 500, json: {} }));
    await page.goto('dashboard');
    for (const name of views.slice(1, 5)) await expect(rows(page, name).first()).toBeVisible();
    await expect(block(page, 'View 5').getByRole('button', { name: 'Try again' })).toBeVisible();
    const message = page.getByRole('main').getByRole('button', { name: 'Try again' });
    await expect(message).toHaveCount(2);
    const last = await block(page, 'View 5').boundingBox();
    expect((await message.last().boundingBox())?.y).toBeGreaterThan((last?.y ?? 0) + (last?.height ?? 0));
    await expect(rows(page, 'View 0').first()).toBeVisible({ timeout: 15_000 });
    await page.waitForTimeout(200);
    expect(await movesOf(page)).toEqual([]);
  });
});

test('changes of somebody else arrive together, and a hidden tab asks nothing', async ({ page }) => {
  const { id, tag } = await createTagView(page, 'Bills', range(101, 2));
  await show(page, [id, await createView(page, 'All', { page_size: 2 })]);
  const say = await messages(page);
  const asked = questions(page);
  await page.goto('dashboard');
  await expect(rows(page, 'Bills')).toHaveCount(2);
  await expect(rows(page, 'All')).toHaveCount(2);
  expect(asked).toHaveLength(2);
  await page.request.patch('api/documents/103/', { data: { tags: [tag] } });
  for (let index = 0; index < 50; index += 1) say(changed);
  await expect(rows(page, 'Bills')).toHaveCount(3);
  expect(asked).toHaveLength(4);
  const look = (isHidden: boolean) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, 'hidden', { value: hidden, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    }, isHidden);
  await look(true);
  await page.request.patch('api/documents/104/', { data: { tags: [tag] } });
  say(changed);
  await page.waitForTimeout(6000);
  expect(asked).toHaveLength(4);
  await look(false);
  await expect(rows(page, 'Bills')).toHaveCount(4);
});

test('going back from a document shows the same place', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 500 });
  await show(page, [await createView(page, 'A'), await createView(page, 'B'), await createView(page, 'C')]);
  await page.goto('dashboard');
  await expect(rows(page, 'C')).toHaveCount(10);
  await rows(page, 'C').last().scrollIntoViewIfNeeded();
  const before = (await block(page, 'C').boundingBox())?.y;
  await rows(page, 'C').last().getByRole('link').last().click();
  await expect(page).toHaveURL(/\/details$/);
  await page.goBack();
  await expect(rows(page, 'C')).toHaveCount(10);
  await expect.poll(async () => (await block(page, 'C').boundingBox())?.y).toBe(before);
});

test('a view without a title in its columns has a table too, and many columns scroll in the block', async ({
  page,
}) => {
  const few = await createView(page, 'Few', { display_fields: ['created', 'correspondent'], page_size: 2 });
  const display_fields = [
    'title',
    'correspondent',
    'created',
    'documenttype',
    'tag',
    'storagepath',
    'owner',
    'added',
  ];
  await show(page, [few, await createView(page, 'Many', { display_fields, page_size: 2 })]);
  await page.setViewportSize({ width: 800, height: 800 });
  await page.goto('dashboard');
  await expect(block(page, 'Few').getByRole('rowheader')).toHaveCount(2);
  await expect(block(page, 'Many').getByRole('columnheader')).toHaveCount(9);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  await page.setViewportSize({ width: 390, height: 800 });
  await expect(block(page, 'Many').getByRole('columnheader')).toHaveText([
    'Actions',
    'Title',
    'Correspondent',
  ]);
  const area = block(page, 'Many').locator('[data-form]');
  expect(await area.evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);
});

test.describe('a new user', () => {
  const welcome = (page: Page) => page.getByRole('region', { name: 'First steps' });

  test('reads what to do first, and it goes away with a document and a view', async ({ page }) => {
    let hasDocuments = false;
    await page.route(/\/api\/documents\/\?/, (route) =>
      hasDocuments
        ? route.continue()
        : route.fulfill({ json: { count: 0, next: null, previous: null, results: [] } }),
    );
    await page.goto('dashboard');
    await expect(welcome(page).getByRole('listitem')).toHaveCount(2);
    hasDocuments = true;
    await page.reload();
    await expect(welcome(page).getByRole('listitem')).toHaveCount(1);
    await expect(welcome(page)).toContainText('Put a saved view here');
    await show(page, [await createView(page, 'Everything', { page_size: 2 })]);
    await page.reload();
    await expect(rows(page, 'Everything')).toHaveCount(2);
    await expect(welcome(page)).toHaveCount(0);
  });

  test('with a view does not see it for a moment while the views are on their way', async ({ page }) => {
    await show(page, [await createView(page, 'Everything', { page_size: 2 })]);
    let release = () => {};
    const held = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/saved_views/**', async (route) => {
      await held;
      await route.continue();
    });
    await page.goto('dashboard');
    await expect(page.getByRole('main')).toContainText('Loading');
    await expect(welcome(page)).toHaveCount(0);
    await expect(page.getByText('There are no saved views here yet')).toHaveCount(0);
    release();
    await expect(rows(page, 'Everything')).toHaveCount(2);
    await expect(welcome(page)).toHaveCount(0);
  });

  test('can take it away for good, and still finds the way to a view', async ({ page }) => {
    await page.goto('dashboard');
    await welcome(page).getByRole('button', { name: 'Do not show this again' }).click();
    await expect(welcome(page)).toHaveCount(0);
    await expect(page.getByText('There are no saved views here yet')).toBeVisible();
    await page.reload();
    await expect(page.getByRole('link', { name: 'Choose from your saved views' })).toBeVisible();
    await expect(welcome(page)).toHaveCount(0);
  });

  test('without the rights for documents sees an empty page without errors', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings'] });
    const asked = questions(page);
    await page.goto('dashboard');
    await expect(page.getByText(/^Hello \W*Anna\W*, this is \W*Depaper\W*\.$/)).toBeVisible();
    await expect(page.getByRole('main').getByRole('region')).toHaveCount(0);
    await expect(page.getByRole('alert')).toHaveCount(0);
    expect(asked).toEqual([]);
  });

  test('without the rights for views has a way to the documents, and reads nothing impossible', async ({
    page,
  }) => {
    const main = page.getByRole('main');
    await asUser(page, { permissions: ['view_document', 'view_uisettings'] });
    await page.goto('dashboard');
    await expect(main.getByRole('link', { name: 'Open the documents' })).toBeVisible();
    await expect(main.getByText(/save them as a view|Put a saved view here/)).toHaveCount(0);
    // Somebody else can share a view.
    await asUser(page, { permissions: ['view_document', 'view_savedview', 'view_uisettings'] });
    await page.reload();
    await expect(main.getByRole('link', { name: 'Choose from your saved views' })).toBeVisible();
    await expect(main.getByText(/save them as a view|Put a saved view here/)).toHaveCount(0);
  });
});

test('a file that falls after a drag without an end is only an upload', async ({ page }) => {
  await withoutLiveConnection(page);
  await show(page, [
    await createView(page, 'A', { page_size: 2 }),
    await createView(page, 'B', { page_size: 2 }),
  ]);
  await page.goto('dashboard');
  await expect(rows(page, 'B')).toHaveCount(2);
  await page.evaluate(async () => {
    const send = (where: Element | null | undefined, type: string, dataTransfer: DataTransfer) =>
      where?.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }));
    const [first, second] = document.querySelectorAll('section[data-view]');
    send(second?.querySelector('[draggable]'), 'dragstart', new DataTransfer());
    await new Promise((done) => setTimeout(done, 100));
    if (!second?.hasAttribute('data-dragged')) throw new Error('The drag has not begun');
    const files = new DataTransfer();
    files.items.add(new File(['A bill'], 'Bill.txt', { type: 'text/plain' }));
    // Without `dragend`, as when the block with the handle goes away.
    for (const type of ['dragenter', 'dragover', 'drop']) send(first, type, files);
  });
  await expect(page.getByText('Bill.txt').first()).toBeVisible();
  expect(await names(page)).toEqual(['A', 'B']);
});

test('documents can be added from the page', async ({ page }) => {
  await withoutLiveConnection(page);
  await page.goto('dashboard');
  const [chooser] = await Promise.all([
    page.waitForEvent('filechooser'),
    page.getByRole('region', { name: 'Add documents' }).getByRole('button', { name: 'Choose files' }).click(),
  ]);
  await chooser.setFiles({ name: 'Bill.txt', mimeType: 'text/plain', buffer: Buffer.from('A bill') });
  await expect(page.getByText('Bill.txt').first()).toBeVisible();
});

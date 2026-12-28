import type { Page, Route } from '@playwright/test';
import {
  allDocuments,
  asUser,
  comeBack,
  documentCount,
  expect,
  ownDocument,
  ownUser,
  test,
  withoutLiveConnection,
} from './test.ts';

test.use({
  expectedMessages: [
    /401|403|50[234]|Failed to load|access control|Failed to fetch|Load failed|NetworkError/,
  ],
});

/** The question of the imports. The number at the entry for tasks has another address. */
const imports = /\/api\/tasks\/\?/;

const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });

// A page asks the server after each new connection. It could notice the end of a session before the user saves.
test.beforeEach(({ page }) => withoutLiveConnection(page));

/** End the session on the document write. Earlier reads must not open the dialog over Save. */
async function endSession(page: Page) {
  let ended = false;
  const expire = (route: Route) => {
    const request = route.request();
    if (!ended) {
      if (request.method() !== 'PATCH' || !/\/api\/documents\/\d+\/$/.test(new URL(request.url()).pathname)) {
        return route.fallback();
      }
      ended = true;
    }
    return route.fulfill({ status: 401, json: { detail: 'No session' } });
  };
  await page.route('**/api/**', expire);
  return () => page.unroute('**/api/**', expire);
}

test('after the end of the session, the user signs in again and loses nothing', async ({ page }) => {
  await page.goto(`documents/${ownDocument(40)}/details`);
  await title(page).fill('Typed before the session ended');
  const beginSession = await endSession(page);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  const dialog = page.getByRole('alertdialog', { name: 'You are signed out' });
  await expect(dialog).toContainText('Your last change was not saved.');
  await expect(dialog).not.toContainText('sign-in.');
  // It is no question that Escape can answer.
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();

  const opened = page.waitForEvent('popup');
  await dialog.getByRole('button', { name: 'Sign in' }).click();
  const signIn = await opened;
  await expect(signIn).toHaveURL(/\/paperless\/accounts\/login\/\?next=%2Fpaperless%2Fsigned-in$/);
  await beginSession();
  const closed = signIn.waitForEvent('close');
  await signIn.getByRole('link', { name: 'Sign in' }).click();
  await closed;

  await expect(dialog).toHaveCount(0);
  await expect(page.getByText(/You are signed in again. Your last change was not saved/)).toBeVisible();
  await expect(title(page)).toHaveValue('Typed before the session ended');
  // The session is there again, so nothing says that it is not.
  await expect(page.getByText(/No session|session has ended/)).toHaveCount(0);
  // The focus is where it was before the dialog came.
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  await expect(save).toBeFocused();
  await expect(page.getByText(/Your last change was not saved/)).toHaveCount(0, { timeout: 1000 });
});

test('a refused window leads to a link, and nothing gets lost', async ({ page, context }) => {
  await page.addInitScript(() => {
    window.open = () => null;
  });
  await page.goto(`documents/${ownDocument(44)}/details`);
  await title(page).fill('Typed before the session ended');
  const beginSession = await endSession(page);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  const dialog = page.getByRole('alertdialog', { name: 'You are signed out' });
  await dialog.getByRole('button', { name: 'Sign in' }).click();
  await expect(dialog.getByRole('alert')).toContainText('Your browser did not open a new window.');
  const opened = context.waitForEvent('page');
  await dialog.getByRole('link', { name: 'Sign in in a new tab' }).click();
  await beginSession();
  await (await opened).getByRole('link', { name: 'Sign in' }).click();
  await expect((await opened).getByRole('heading', { level: 1 })).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await expect(title(page)).toHaveValue('Typed before the session ended');
});

test('when another user signs in, nothing of the first one stays', async ({ page }) => {
  await page.goto(`documents/${ownDocument(41)}/details`);
  await title(page).fill('Private');
  const beginSession = await endSession(page);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('alertdialog')).toBeVisible();
  await beginSession();
  await asUser(page, { id: 2, username: 'ben', first_name: 'Ben' });
  const loaded = page.waitForEvent('load');
  // The window gets the focus when the user comes back to it.
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await loaded;
  await expect(page.getByRole('button', { name: /^.Ben/ })).toBeVisible();
  await expect(title(page)).not.toHaveValue('Private');
});

test('a server that is away is noticed, and the page goes on when it is back', async ({ page }) => {
  await page.goto(`documents/${ownDocument(42)}/details`);
  await title(page).fill('Typed while the server is away');
  await page.route(/\/(api|healthz)/, (route) => route.fulfill({ status: 502, body: 'Bad gateway' }));
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  const notice = page.getByText('The server does not answer. Depaper tries again by itself.');
  await expect(notice).toBeVisible();
  await page.getByRole('button', { name: 'Try now' }).click();
  await expect(notice).toBeVisible();
  await page.unroute(/\/(api|healthz)/);
  await expect(notice).toHaveCount(0);
  await expect(title(page)).toHaveValue('Typed while the server is away');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
});

/** How a proxy or the network answers for one address, and an own document for each. */
const failures = [
  ['with 502', 257, (route: Route) => route.fulfill({ status: 502, body: 'Bad gateway' })],
  ['with 503', 258, (route: Route) => route.fulfill({ status: 503, body: 'Too many requests' })],
  ['with a closed connection', 277, (route: Route) => route.abort('connectionreset')],
] as const;

for (const [name, number, fail] of failures) {
  test(`one address that fails ${name} is asked slowly, and the rest goes on`, async ({ page }) => {
    const asked: string[] = [];
    page.on('request', (request) => asked.push(new URL(request.url()).pathname));
    const times = (path: string) => asked.filter((one) => one.endsWith(path)).length;
    await page.route(imports, fail);
    await page.goto('documents');
    await expect(documentCount(page)).toHaveText(allDocuments);
    const notice = page.getByText('The state of the imports does not load. Depaper tries again by itself.');
    await expect(notice).toBeVisible();
    await expect(page.getByText('The server does not answer.')).toHaveCount(0);
    await page
      .getByRole('link', { name: /^Settings/ })
      .first()
      .click();
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    // After 0, 1, 3 and 7 seconds.
    await expect.poll(() => times('/api/tasks/')).toBe(4);
    await page.waitForTimeout(3000);
    expect(times('/api/tasks/')).toBe(4);
    expect(times('/healthz')).toBe(4);
    // Nothing else loads again. The language and the rights of the user come only once too.
    expect(times('/api/tags/')).toBeLessThanOrEqual(1);
    expect(times('/api/ui_settings/')).toBeLessThanOrEqual(1);
    await page.unroute(imports);
    await page.getByRole('button', { name: 'Try now' }).click();
    await expect(notice).toHaveCount(0);
  });

  test(`names that fail ${name} on an open document are asked for slowly, and come later`, async ({
    page,
    request,
  }) => {
    const id = ownDocument(number);
    /** Newer than the names of the page. */
    const added = { tags: 11, correspondents: 1 };
    let state: 'old' | 'broken' | 'back' = 'old';
    const asked: string[] = [];
    page.on('request', (one) => asked.push(new URL(one.url()).pathname));
    const times = (path: string) => asked.filter((one) => one.endsWith(path)).length;
    for (const [kind, newest] of Object.entries(added))
      await page.route(`**/api/${kind}/*`, async (route) => {
        if (state === 'broken') return fail(route);
        if (state === 'back') return route.continue();
        const answer = await (await route.fetch()).json();
        const results = answer.results.filter((one: { id: number }) => one.id !== newest);
        return route.fulfill({ json: { ...answer, count: results.length, results } });
      });
    await page.goto(`documents/${id}/details`);
    await expect(title(page)).toBeVisible();
    const tags = page.getByRole('grid', { name: 'Tags', exact: true }).getByRole('row');
    state = 'broken';
    const data = { tags: [8, added.tags], correspondent: added.correspondents };
    expect((await request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
    asked.length = 0;
    await comeBack(page);
    await expect(tags.filter({ hasText: 'private' })).toBeVisible();
    // Both lists together, after 0, 1, 3 and 7 seconds. On a busy computer, a list can fail so late that it is
    // asked once more.
    await expect.poll(() => times('/api/tags/'), { timeout: 15_000 }).toBeGreaterThanOrEqual(4);
    await page.waitForTimeout(3000);
    for (const path of ['/api/tags/', '/api/correspondents/', '/healthz'])
      expect(times(path)).toBeLessThanOrEqual(5);
    expect(times(`/api/documents/${id}/`)).toBeLessThanOrEqual(2);
    expect(times('/api/ui_settings/')).toBeLessThanOrEqual(1);
    state = 'back';
    await page.getByRole('button', { name: 'Try now' }).click();
    await expect(tags.filter({ hasText: 'Kitchen' })).toBeVisible();
    await expect(tags.filter({ hasText: 'private' })).toHaveCount(0);
  });
}

test('an address that names a time is not asked before it', async ({ page }) => {
  const asked: number[] = [];
  await page.route(imports, (route) => {
    asked.push(Date.now());
    return route.fulfill({ status: 504, headers: { 'Retry-After': '6' }, body: 'Gateway timeout' });
  });
  await page.goto('documents');
  await expect.poll(() => asked.length, { timeout: 20_000 }).toBe(2);
  const [before = 0, after = 0] = asked;
  expect(after - before).toBeGreaterThanOrEqual(5900);
});

test('a save that a gateway gives up on says that nobody knows the result', async ({ page }) => {
  const id = ownDocument(242);
  let isLost = false;
  await page.route(`**/api/documents/${id}/**`, async (route) => {
    if (route.request().method() === 'PATCH') {
      await route.fetch();
      isLost = true;
    }
    // The page asks for the document again to see whether the server has the changes. That fails too.
    if (!isLost) return route.fallback();
    return route.fulfill({ status: 504, headers: { 'Retry-After': '5' }, body: 'Gateway timeout' });
  });
  await page.goto(`documents/${id}/details`);
  await title(page).fill('A new title');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('nobody knows yet whether it has your changes')).toBeVisible();
  await expect(title(page)).toHaveValue('A new title');
  // As soon as the page hears from the server again, it knows.
  await page.unroute(`**/api/documents/${id}/**`);
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible({ timeout: 20_000 });
});

test('a list that fails says so, and comes back by itself', async ({ page }) => {
  const list = /\/api\/tags\//;
  await page.route(list, (route) => route.fulfill({ status: 502, body: 'Bad gateway' }));
  await page.goto('attributes/tags');
  const failure = page.getByRole('main').getByRole('alert');
  await expect(failure).toContainText('The server does not answer.');
  await expect(page.getByText('A part of this page does not load.')).toBeVisible();
  await page.unroute(list);
  await expect(page.getByRole('row').nth(1)).toBeVisible();
  await expect(failure).toHaveCount(0);
  await expect(page.getByText('A part of this page does not load.')).toHaveCount(0);
});

test('what a page has not loaded is over when the user leaves it', async ({ page }) => {
  let asked = 0;
  await page.route('**/api/tags/*', (route) => {
    asked += 1;
    return route.fulfill({ status: 502, body: 'Bad gateway' });
  });
  await page.goto('attributes/tags');
  const notice = page.getByText('A part of this page does not load.');
  await expect(notice).toBeVisible();
  await page
    .getByRole('link', { name: /^Settings/ })
    .first()
    .click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  await expect(notice).toHaveCount(0);
  const before = asked;
  await page.waitForTimeout(6000);
  await expect(notice).toHaveCount(0);
  expect(asked).toBe(before);
});

test('a search that fails is over when the user searches for something else', async ({ page }) => {
  let asked = 0;
  await page.route(/\/api\/documents\/\?.*title_search=slow/, (route) => {
    asked += 1;
    return route.fulfill({ status: 504, body: 'Gateway timeout' });
  });
  await page.goto('documents?title_search=slow');
  const notice = page.getByText('A part of this page does not load.');
  await expect(notice).toBeVisible();
  const field = page.getByRole('searchbox', { name: 'Title' });
  await field.fill('piano');
  await field.press('Enter');
  await expect(page.locator('[data-document]').first()).toContainText('Piano');
  await expect(notice).toHaveCount(0);
  const before = asked;
  await page.waitForTimeout(6000);
  await expect(notice).toHaveCount(0);
  expect(asked).toBe(before);
});

test('a save that fails again and again is no part that does not load', async ({ page }) => {
  const id = ownDocument(243);
  let asked = 0;
  await page.route(`**/api/documents/${id}/**`, (route) => {
    if (route.request().method() !== 'PATCH') return route.fallback();
    asked += 1;
    return route.fulfill({ status: 502, body: 'Bad gateway' });
  });
  await page.goto(`documents/${id}/details`);
  await title(page).fill('A new title');
  const failure = page.getByRole('main').getByRole('alert');
  for (const times of [1, 2, 3, 4]) {
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect.poll(() => asked).toBe(times);
    await expect(failure).toContainText('The server did not answer');
    await page.waitForTimeout(1500);
  }
  await expect(page.getByText('Depaper tries again by itself.')).toHaveCount(0);
  expect(asked).toBe(4);
  await expect(title(page)).toHaveValue('A new title');
});

test('a page that cannot begin because of one address goes on when it answers', async ({ page }) => {
  let isBroken = true;
  await page.route('**/api/ui_settings/', (route) =>
    isBroken ? route.fulfill({ status: 502, body: 'Bad gateway' }) : route.continue(),
  );
  await page.goto('documents');
  await expect(page.getByText('A part of this page does not load.')).toBeVisible();
  isBroken = false;
  await expect(documentCount(page)).toHaveText(allDocuments, { timeout: 30_000 });
});

test('a busy server takes neither a save nor a file, and both can be sent again', async ({
  page,
  context,
}) => {
  // Other tests must not see the import.
  await ownUser(context);
  let isBusy = true;
  const refuse = (route: Route) => {
    if (!isBusy || route.request().method() === 'GET') return route.fallback();
    const json = { detail: 'The database is locked.' };
    return route.fulfill({ status: 503, headers: { 'Retry-After': '1' }, json });
  };
  await page.route('**/api/documents/**', refuse);
  await page.goto('documents/12/details');
  await page.getByRole('textbox', { name: 'Title' }).fill('A new title');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  const notice = page.getByRole('main').getByRole('alert');
  await expect(notice).toContainText('The server cannot do this now. Try again in a moment.');
  await expect(notice).toContainText('The database is locked.');
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('A new title');
  const bill = { name: 'bill.pdf', mimeType: 'application/pdf', buffer: Buffer.from('bill') };
  await page.locator('input[type=file]').first().setInputFiles([bill]);
  const entry = page.getByRole('region', { name: 'Import status' }).getByRole('listitem');
  await expect(entry).toContainText('The server cannot do this now. Try again in a moment.');
  isBusy = false;
  await entry.getByRole('button', { name: 'Send it again' }).click();
  await expect(entry.getByRole('link', { name: 'bill' })).toBeVisible();
  await expect(page.getByText('The server does not answer.')).toHaveCount(0);
});

for (const [name, wait] of [
  ['a busy server is asked once more', '1'],
  ['a server that is busy for longer says so, and the user can try again', '30'],
] as const) {
  test(name, async ({ page }) => {
    const isLong = wait === '30';
    let requests = 0;
    await page.route('**/api/documents/?*', (route) => {
      // The small question whether the list has changed comes after the list.
      if (route.request().url().includes('fields=')) return route.continue();
      requests += 1;
      if (requests > 1) return route.continue();
      const json = { detail: 'Too many slow searches run at the moment.' };
      return route.fulfill({ status: 503, headers: { 'Retry-After': wait }, json });
    });
    await page.goto('documents');
    const notice = page.getByRole('alert');
    if (isLong) {
      await expect(notice).toContainText('The server cannot do this now. Try again in a moment.');
      await expect(notice).toContainText('Too many slow searches run at the moment.');
      await expect(page.getByText('A part of this page does not load.')).toBeVisible();
      await notice.getByRole('button', { name: 'Try again' }).click();
    }
    await expect(documentCount(page)).toHaveText(allDocuments);
    expect(requests).toBe(2);
    // It has answered, so it is not away.
    await expect(page.getByText('The server does not answer.')).toHaveCount(0);
    await expect(page.getByText('A part of this page does not load.')).toHaveCount(0);
    await expect(notice).toHaveCount(0);
  });
}

test('names that a busy server refuses for some time come without the user', async ({ page }) => {
  let first = 0;
  let requests = 0;
  await page.route('**/api/tags/*', (route) => {
    first ||= Date.now();
    requests += 1;
    if (Date.now() - first > 15_000) return route.continue();
    const json = { detail: 'The database is locked.' };
    return route.fulfill({ status: 503, headers: { 'Retry-After': '3' }, json });
  });
  await page.goto('documents?tags__id__all=4');
  const card = page.locator('[data-document]').first();
  await expect(card).toBeVisible();
  await expect(page.getByText('A part of this page does not load.')).toBeVisible();
  await expect(card.getByText('House', { exact: true })).toBeVisible({ timeout: 35_000 });
  await expect(page.getByText('A part of this page does not load.')).toHaveCount(0);
  expect(requests).toBeLessThanOrEqual(8);
});

test('after a refusal, the controls follow the new rights', async ({ page, request }) => {
  const id = ownDocument(43);
  await request.patch(`api/documents/${id}/`, { data: { owner: 1 } });
  await page.goto(`documents/${id}/details`);
  await title(page).fill('Not allowed any more');
  await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('You do not have the right to do this.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveCount(0);
  await expect(title(page)).toHaveValue('Not allowed any more');
  await expect(page.getByRole('navigation').getByRole('link', { name: /Trash/ })).toHaveCount(0);
});

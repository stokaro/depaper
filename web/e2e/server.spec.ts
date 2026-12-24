import type { Page, Route } from '@playwright/test';
import {
  allDocuments,
  asUser,
  documentCount,
  expect,
  ownDocument,
  ownUser,
  test,
  withoutLiveConnection,
} from './test.ts';

test.use({
  expectedMessages: [
    /401|403|502|503|Failed to load|access control|Failed to fetch|Load failed|NetworkError/,
  ],
});

const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });

// A page asks the server after each new connection. It could notice the end of a session before the user saves.
test.beforeEach(({ page }) => withoutLiveConnection(page));

/** Ends the session of the page. Every answer of the API is then 401. */
async function endSession(page: Page) {
  // The preview would notice it too while its file is on the way, and before the user saves.
  await expect(page.locator('.textLayer span').first()).toBeVisible();
  await page.route('**/api/**', (route) => route.fulfill({ status: 401, json: { detail: 'No session' } }));
  return () => page.unroute('**/api/**');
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
  await expect(notice).toContainText('The server has too much to do. Try again in a moment.');
  await expect(notice).toContainText('The database is locked.');
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('A new title');
  const bill = { name: 'bill.pdf', mimeType: 'application/pdf', buffer: Buffer.from('bill') };
  await page.locator('input[type=file]').first().setInputFiles([bill]);
  const entry = page.getByRole('region', { name: 'Import status' }).getByRole('listitem');
  await expect(entry).toContainText('The server has too much to do. Try again in a moment.');
  isBusy = false;
  await entry.getByRole('button', { name: 'Send it again' }).click();
  await expect(entry.getByRole('link', { name: 'bill' })).toBeVisible();
  await expect(page.getByText('The server does not answer.')).toHaveCount(0);
});

for (const [name, refusals] of [
  ['a busy server is asked once more', 1],
  ['a server that stays busy says so, and the user can try again', 2],
] as const) {
  test(name, async ({ page }) => {
    let requests = 0;
    await page.route('**/api/documents/?*', (route) => {
      // The small question whether the list has changed comes after the list.
      if (route.request().url().includes('fields=')) return route.continue();
      requests += 1;
      if (requests > refusals) return route.continue();
      const json = { detail: 'Too many slow searches run at the moment.' };
      return route.fulfill({ status: 503, headers: { 'Retry-After': '1' }, json });
    });
    await page.goto('documents');
    const notice = page.getByRole('alert');
    if (refusals > 1) {
      await expect(notice).toContainText('The server has too much to do. Try again in a moment.');
      await expect(notice).toContainText('Too many slow searches run at the moment.');
      expect(requests).toBe(2);
      await notice.getByRole('button', { name: 'Try again' }).click();
    }
    await expect(documentCount(page)).toHaveText(allDocuments);
    expect(requests).toBe(refusals + 1);
    // It has answered, so it is not away.
    await expect(page.getByText('The server does not answer.')).toHaveCount(0);
    await expect(notice).toHaveCount(0);
  });
}

test('after a refusal, the controls follow the new rights', async ({ page }) => {
  await page.goto(`documents/${ownDocument(43)}/details`);
  await title(page).fill('Not allowed any more');
  await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  await page.route(/api\/documents\/\d+\//, (route) =>
    route.request().method() === 'PATCH' ? route.fulfill({ status: 403, json: {} }) : route.fallback(),
  );
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('You do not have the right to do this.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveCount(0);
  await expect(title(page)).toHaveValue('Not allowed any more');
  await expect(page.getByRole('navigation').getByRole('link', { name: /Trash/ })).toHaveCount(0);
});

import { asUser, expect, test } from './test.ts';

test('the first page shows who is signed in, and the way out', async ({ page }) => {
  await page.goto('');
  await expect(page).toHaveURL(/\/paperless\/dashboard$/);
  await page.getByRole('button', { name: /Anna/ }).click();
  await expect(page.getByText('Signed in as \u2068anna\u2069')).toBeVisible();
  const signOut = page.getByRole('menuitem', { name: 'Sign out' });
  await expect(signOut).toHaveAttribute('href', '/paperless/accounts/logout/');
  await signOut.click();
  await expect(page).toHaveURL(/\/paperless\/accounts\/logout\/$/);
});

test('the language of the user wins over the one of the browser', async ({ page }) => {
  await asUser(page, { settings: { language: 'de-de' } });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Übersicht' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'de-DE');
});

test.describe('without a session', () => {
  test.use({ expectedMessages: [/40[14]/] });
  test('the interface leads to the sign-in page and back', async ({ page }) => {
    await page.route('**/api/ui_settings/', (route) => route.fulfill({ status: 401, json: {} }));
    await page.goto('documents?sort=title');
    await expect(page).toHaveURL(
      /\/paperless\/accounts\/login\/\?next=%2Fpaperless%2Fdocuments%3Fsort%3Dtitle$/,
    );
  });
});

test('a change carries the token of the cookie with the prefix of the server', async ({ page, context }) => {
  await page.route('**/details', async (route) => {
    const answer = await route.fetch();
    const body = (await answer.text()).replace(
      'name="cookie-prefix" content=""',
      'name="cookie-prefix" content="a_"',
    );
    await route.fulfill({ response: answer, body });
  });
  const url = new URL('/', test.info().project.use.baseURL).href;
  await context.addCookies([
    { name: 'csrftoken', value: 'other', url },
    { name: 'a_csrftoken', value: 'right', url },
  ]);
  await page.goto('documents/1900/details');
  const change = page.waitForRequest((request) => request.method() === 'PATCH');
  await page.getByRole('textbox', { name: 'Title' }).fill('New title');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  expect(await (await change).headerValue('x-csrftoken')).toBe('right');
});

test.describe('before the interface has started', () => {
  test.use({ expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|access control/] });

  test('a page without its scripts says so after some seconds, and loads again', async ({ page }) => {
    await page.route(/\/assets\/.*\.js$/, (route) => route.abort());
    await page.goto('documents');
    const again = page.getByRole('button', { name: 'Load the page again' });
    await expect(page.getByText('Loading')).toBeVisible();
    await expect(again).toBeHidden();
    // Nobody has to wait for the ten seconds here.
    await page.locator('.slow').evaluate((part) => {
      for (const animation of part.getAnimations()) animation.finish();
    });
    await expect(page.getByRole('alert')).toContainText('Depaper has not started yet.');
    await page.unroute(/\/assets\/.*\.js$/);
    await again.click();
    await expect(page.getByRole('heading', { level: 1, name: 'Documents' })).toBeVisible();
    await expect(again).toHaveCount(0);
  });

  test('a page has the mode that the server has written into it', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await page.route('**/documents', async (route) => {
      const answer = await route.fetch();
      const body = (await answer.text()).replace('<html lang="en">', '<html lang="en" data-theme="dark">');
      await route.fulfill({ response: answer, body });
    });
    await page.route(/\/assets\/.*\.js$/, (route) => route.abort());
    await page.goto('documents');
    await expect(page.locator('html')).toHaveCSS('background-color', 'rgb(18, 24, 28)');
  });
});

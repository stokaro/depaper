import type { BrowserContext, Locator, Page } from '@playwright/test';
import { serverSettings } from '../dev/trash.ts';
import { asUser, expect, muchLater, ownUser, showAs, test } from './test.ts';

const token = (page: Page, name: string) =>
  page.evaluate((property) => {
    const sample = document.createElement('i');
    sample.style.color = `var(${property})`;
    document.body.append(sample);
    const { color } = getComputedStyle(sample);
    sample.remove();
    return color;
  }, name);

const narrow = (page: Page) => page.getByRole('button', { name: 'Show only the icons' });
const fold = (page: Page) => page.getByRole('button', { name: /^Entries below .Attributes/ });

test('the stored color is there, and a change leaves unknown keys alone', async ({ page }) => {
  const stored = await asUser(page, {
    settings: { theme: { color: '#7722aa' }, x_other: { a: 1 }, app_title: 'Old copy', version: '3.6.3' },
  });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  expect(await token(page, '--press')).toBe('rgb(119, 34, 170)');
  await narrow(page).click();
  await expect.poll(() => stored.writes).toBe(1);
  // The title and the version belong to the server, so they are not sent back.
  expect(stored.settings).toEqual({ theme: { color: '#7722aa' }, x_other: { a: 1 }, slim_sidebar: true });
});

test('the names of the pages appear at the icons for the pointer and for the keyboard', async ({
  page,
  browserName,
}) => {
  await asUser(page, { settings: { slim_sidebar: 'true' } });
  await page.goto('dashboard');
  const link = page.getByRole('navigation').getByRole('link', { name: 'Documents' });
  expect((await link.boundingBox())?.width).toBeLessThan(60);
  // A real pointer comes from somewhere.
  await page.mouse.move(600, 600);
  await link.hover();
  await expect(page.getByRole('tooltip')).toHaveText('Documents');
  await page.mouse.move(600, 600);
  await expect(page.getByRole('tooltip')).toHaveCount(0);
  await page.getByRole('navigation').getByRole('link', { name: 'Dashboard' }).focus();
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await expect(link).toBeFocused();
  await expect(page.getByRole('tooltip')).toHaveText('Documents');
});

test('hidden entries and folded groups stay as the user has left them', async ({ page }) => {
  const stored = await asUser(page, {
    settings: { sidebar: { hidden_items: ['workflows', 'documentation'] } },
  });
  await page.goto('dashboard');
  const navigation = page.getByRole('navigation');
  await expect(navigation.getByRole('link', { name: 'Tags' })).toBeVisible();
  await expect(navigation.getByRole('link', { name: /Workflows|Documentation/ })).toHaveCount(0);
  await fold(page).click();
  await expect(navigation.getByRole('link', { name: 'Tags' })).toHaveCount(0);
  await expect.poll(() => stored.settings).toMatchObject({ attributes_sections_collapsed: ['attributes'] });
  await page.reload();
  await expect(fold(page)).toHaveAttribute('aria-expanded', 'false');
});

for (const { dark_mode, scheme, isDark } of [
  { dark_mode: { use_system: false, enabled: 'true' }, scheme: 'light', isDark: true },
  { dark_mode: { use_system: false, enabled: 'false' }, scheme: 'dark', isDark: false },
  { dark_mode: { use_system: true, enabled: 'true' }, scheme: 'light', isDark: false },
  { dark_mode: null, scheme: 'dark', isDark: true },
] as const) {
  test(`${JSON.stringify(dark_mode)} is ${isDark ? 'dark' : 'light'} in a ${scheme} browser`, async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await asUser(page, { settings: { dark_mode } });
    await page.goto('dashboard');
    await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
    expect(await token(page, '--sheet')).toBe(isDark ? 'rgb(27, 35, 40)' : 'rgb(253, 253, 252)');
  });
}

/** The color that a phone gives to its own bar. Browsers take the first one that fits to the mode of the system. */
const barColor = (page: Page) =>
  page.evaluate(
    () =>
      [...document.querySelectorAll<HTMLMetaElement>('meta[name=theme-color]')].find(
        ({ media }) => matchMedia(media).matches,
      )?.content,
  );

test('"as the system" follows the system without a reload, and the bar of the browser too', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await asUser(page, { settings: { dark_mode: { use_system: true } } });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  expect(await token(page, '--steel')).toBe('rgb(223, 229, 233)');
  expect(await barColor(page)).toBe('#dfe5e9');
  await page.emulateMedia({ colorScheme: 'dark' });
  expect(await token(page, '--steel')).toBe('rgb(18, 24, 28)');
  expect(await barColor(page)).toBe('#12181c');
});

test('the bar of the browser has the mode that the user has chosen', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await asUser(page, { settings: { dark_mode: { use_system: false, enabled: true } } });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  expect(await barColor(page)).toBe('#12181c');
  await page.emulateMedia({ colorScheme: 'dark' });
  expect(await barColor(page)).toBe('#12181c');
});

test('two tabs keep the changes of each other', async ({ context }) => {
  const [first, second] = [await context.newPage(), await context.newPage()];
  const stored = await asUser(first, { settings: { x_other: 1 } });
  // Both tabs talk to the same store.
  await second.route('**/api/ui_settings/', async (route) => {
    if (route.request().method() !== 'POST') {
      const answer = await (await route.fetch()).json();
      return route.fulfill({ json: { ...answer, settings: stored.settings } });
    }
    stored.settings = route.request().postDataJSON().settings;
    return route.fulfill({ json: { success: true } });
  });
  await first.goto('dashboard');
  await second.goto('dashboard');
  await narrow(first).click();
  await expect.poll(() => stored.settings).toEqual({ x_other: 1, slim_sidebar: true });
  // The other tab follows without a reload.
  await expect(narrow(second)).toHaveCount(0);
  await second.getByRole('button', { name: 'Show the names of the pages' }).click();
  await fold(second).click();
  await expect
    .poll(() => stored.settings)
    .toEqual({ x_other: 1, slim_sidebar: false, attributes_sections_collapsed: ['attributes'] });
  await expect(fold(first)).toHaveAttribute('aria-expanded', 'false');
});

test('a user without the right to save keeps a choice until the next reload', async ({ page }) => {
  const stored = await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  await page.goto('dashboard');
  await narrow(page).click();
  await expect(narrow(page)).toHaveCount(0);
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  expect(stored.writes).toBe(0);
  await page.reload();
  await expect(narrow(page)).toBeVisible();
});

test.describe('when the user leaves during a save', () => {
  const narrowed = {
    ...serverSettings,
    whats_new: { last_seen_version: serverSettings.depaper_version },
    slim_sidebar: true,
  };
  const slow = (page: Page, method: string) =>
    page.route('**/api/ui_settings/', async (route) => {
      if (route.request().method() === method) await new Promise((done) => setTimeout(done, 1500));
      await route.continue();
    });
  const stored = async ({ request }: BrowserContext) =>
    (await (await request.get('api/ui_settings/')).json()).settings;

  test('a change that is on its way arrives', async ({ page, context, browserName }) => {
    test.skip(browserName !== 'chromium', 'Playwright ends a request that it holds back in other browsers.');
    await ownUser(context);
    await page.goto('dashboard');
    await expect(narrow(page)).toBeVisible();
    await slow(page, 'POST');
    // The first visit can also save the installed version.
    const sent = page.waitForRequest(
      (request) =>
        request.method() === 'POST' &&
        request.url().endsWith('/api/ui_settings/') &&
        request.postDataJSON().settings?.slim_sidebar === true,
    );
    await narrow(page).click();
    await sent;
    await page.goto('about:blank');
    await expect.poll(() => stored(context)).toEqual(narrowed);
  });

  test('the browser asks if the change is not sent yet', async ({ page, context }) => {
    await ownUser(context);
    await page.goto('dashboard');
    await expect(narrow(page)).toBeVisible();
    await slow(page, 'GET');
    const question = page.waitForEvent('dialog');
    await narrow(page).click();
    await page.evaluate(() => setTimeout(() => location.assign('about:blank')));
    expect((await question).type()).toBe('beforeunload');
    await (await question).dismiss();
    await expect.poll(() => stored(context)).toEqual(narrowed);
  });
});

test.describe('when the server fails', () => {
  test.use({ expectedMessages: [/500|Failed to load/] });

  test('at the start, nothing is written until the preferences are there', async ({ page }) => {
    const writes: string[] = [];
    page.on('request', (request) => {
      if (request.method() !== 'GET') writes.push(request.url());
    });
    await page.route('**/api/ui_settings/', (route) =>
      route.fulfill({ status: 500, headers: muchLater, json: {} }),
    );
    await page.goto('documents');
    await expect(page.getByRole('heading', { name: 'Depaper cannot start' })).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('The server has a problem.');
    await narrow(page).click();
    await expect(narrow(page)).toHaveCount(0);
    expect(writes).toEqual([]);

    await page.unroute('**/api/ui_settings/');
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('heading', { name: 'Documents' })).toBeVisible();
    await expect(narrow(page)).toBeVisible();
  });

  test('during a save, the choice stays and the user is told', async ({ page }) => {
    await asUser(page, {});
    await page.goto('dashboard');
    await expect(narrow(page)).toBeVisible();
    await page.route('**/api/ui_settings/', (route) =>
      route.request().method() === 'POST' ? route.fulfill({ status: 500, json: {} }) : route.fallback(),
    );
    await narrow(page).click();
    await expect(page.getByText('Your choice could not be saved.').first()).toBeVisible();
    await expect(narrow(page)).toHaveCount(0);
  });
});

test.describe('in the dark', () => {
  test.use({ colorScheme: 'dark' });

  test('the pictures of the list are inverted, and a document that is open is not', async ({ page }) => {
    const filterOf = (part: Locator) => part.evaluate((element) => getComputedStyle(element).filter);
    await showAs(page, 'smallCards');
    await page.goto('documents');
    const picture = page.locator('[data-document] img').first();
    await expect(picture).toBeVisible();
    expect(await filterOf(picture)).toContain('invert(1)');
    await page.emulateMedia({ colorScheme: 'light' });
    expect(await filterOf(picture)).toBe('none');
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.goto('documents/12/preview');
    const sheet = page.locator('.page canvas').first();
    await expect(sheet).toBeVisible();
    const filters = await sheet.evaluate((element) => {
      const all = [];
      for (let one: Element | null = element; one; one = one.parentElement)
        all.push(getComputedStyle(one).filter);
      return all;
    });
    expect(new Set(filters)).toEqual(new Set(['none']));
  });

  test('the pictures keep their colors if the user wants it', async ({ page }) => {
    await asUser(page, { settings: { dark_mode: { thumb_inverted: false } } });
    await showAs(page, 'smallCards');
    await page.goto('documents');
    const picture = page.locator('[data-document] img').first();
    await expect(picture).toBeVisible();
    expect(await picture.evaluate((element) => getComputedStyle(element).filter)).toBe('none');
  });
});

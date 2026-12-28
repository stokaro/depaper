import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { violations } from '../e2e/violations.ts';
import { headers, headersOf, newUser, signIn } from './users.ts';

/**
 * The interface with the real server. The tests of `e2e` cover more cases, but
 * their server is synthetic. These here show that the two agree.
 */
const places = [
  { name: 'without a proxy', base: 'http://localhost:9480' },
  { name: 'caddy, a path', base: 'https://localhost:9464/paperless' },
];

const mine = ['view_uisettings', 'add_uisettings', 'change_uisettings'];

const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const userMenu = (page: Page) => page.getByRole('banner').getByRole('button', { name: /^.Anna.: your/ });
const narrow = (page: Page) => page.getByRole('button', { name: 'Show only the icons' });
const wide = (page: Page) => page.getByRole('button', { name: 'Show the names of the pages' });

for (const { name, base } of places) {
  test.describe(name, () => {
    const settings = `${base}/api/ui_settings/`;

    test('a bookmark leads to its page after the sign-in, with one greeting', async ({ page, request }) => {
      const user = await newUser(request, base, [...mine, 'view_tag', 'view_workflow']);
      await page.goto(`${base}/tags?name=a`);
      await signIn(page, user);
      await expect(page).toHaveURL(`${base}/attributes/tags?name=a`);
      await expect(heading(page)).toHaveText('Tags');
      await expect(page).toHaveTitle('Tags – Depaper');
      await expect(page.getByText(/^Hello .Anna., you are signed in\.$/)).toBeVisible();
      await page.reload();
      await expect(userMenu(page)).toBeVisible();
      await expect(page.getByText(/^Hello/)).toHaveCount(0);
      expect((await page.context().cookies(base)).map((cookie) => cookie.name).join()).not.toContain(
        'notice',
      );

      // The navigation has what the user may see, and an address that is typed says why it does not open.
      const navigation = page.getByRole('navigation', { name: 'Main navigation' });
      await expect(navigation.getByRole('link', { name: /Workflows/ })).toBeVisible();
      await expect(navigation.getByRole('link', { name: /Mail|Trash|Logs|Correspondents/ })).toHaveCount(0);
      await page.goto(`${base}/logs`);
      await expect(page.getByText('You do not have the right')).toBeVisible();
      await page.goto(`${base}/no-such-page`);
      await expect(heading(page)).toHaveText('Nothing is here');
    });

    test('the chosen language is the one of the messages and of the page after the sign-out', async ({
      page,
      request,
    }) => {
      const user = await newUser(request, base, mine);
      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await userMenu(page).click();
      await page.getByRole('menuitem', { name: 'Language and dates' }).click();
      await page
        .getByRole('button', { name: /Language$/ })
        .first()
        .click();
      await page.getByRole('option', { name: 'Deutsch' }).click();
      await expect(page.getByRole('dialog', { name: 'Sprache und Datum' })).toBeVisible();
      await page.getByRole('dialog').getByRole('button', { name: 'Schließen' }).click();
      // The server itself writes this text.
      const messageLanguage = () =>
        page.evaluate(async (address) => {
          const { headers } = await fetch(address);
          return headers.get('content-language');
        }, `${base}/api/documents/999999999/`);
      await expect.poll(messageLanguage).toBe('de');
      await page.reload();
      await expect(heading(page)).toHaveText('Übersicht');
      await page
        .getByRole('banner')
        .getByRole('button', { name: /Ihr Konto/ })
        .click();
      await page.getByRole('menuitem', { name: 'Abmelden' }).click();
      await expect(page.locator('html')).toHaveAttribute('lang', /^de/);
      await expect(page.getByText('Sie sind abgemeldet.')).toBeVisible();
      await expect(heading(page)).toHaveText('Anmelden');
    });

    test('a shared browser speaks the language of each user', async ({ page, request }) => {
      const messageLanguage = () =>
        page.evaluate(async (address) => {
          const { headers } = await fetch(address);
          return headers.get('content-language');
        }, `${base}/api/documents/999999999/`);
      // The first one has chosen German in another browser.
      const [bert, carl] = [await newUser(request, base, mine), await newUser(request, base, mine)];
      const data = { settings: { language: 'de-de' } };
      expect((await request.post(settings, { headers: headersOf(bert), data })).status()).toBe(200);
      await page.goto(`${base}/dashboard`);
      await signIn(page, bert);
      await expect(heading(page)).toHaveText('Übersicht');
      expect(await messageLanguage()).toBe('de');

      // The next one has never chosen a language, and gets the one of the browser back.
      await page.goto(`${base}/accounts/logout/`);
      await page.goto(`${base}/dashboard`);
      await signIn(page, carl);
      await expect(heading(page)).toHaveText('Übersicht');
      await page
        .getByRole('banner')
        .getByRole('button', { name: /Ihr Konto/ })
        .click();
      await page.getByRole('menuitem', { name: 'Sprache und Datum' }).click();
      await page.getByRole('button', { name: /Sprache$/ }).click();
      await page.getByRole('option', { name: /^Sprache des Browsers/ }).click();
      await expect(page.getByRole('dialog', { name: 'Language and dates' })).toBeVisible();
      await expect.poll(messageLanguage).toBe('en');
      await page.reload();
      await expect(heading(page)).toHaveText('Dashboard');
    });

    test('preferences keep the keys of other clients and the changes of another tab', async ({
      page,
      context,
      request,
    }) => {
      const user = await newUser(request, base, [...mine, 'view_tag']);
      const own = headersOf(user);
      const stored = async () => (await (await request.get(settings, { headers: own })).json()).settings;
      const save = (value: object) => request.post(settings, { headers: own, data: { settings: value } });
      expect((await save({ x_other: { a: [1] }, theme: { color: '#7722aa' } })).status()).toBe(200);

      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await expect(userMenu(page)).toBeVisible();
      const other = await context.newPage();
      await other.goto(`${base}/dashboard`);
      await expect(userMenu(other)).toBeVisible();

      await narrow(page).click();
      await expect.poll(stored).toMatchObject({ slim_sidebar: true });
      // The other tab has it too, and its own change does not take it back.
      await expect(wide(other)).toBeVisible();
      await wide(other).click();
      await expect.poll(stored).toMatchObject({ slim_sidebar: false });
      await other.getByRole('button', { name: /^Entries below .Attributes/ }).click();
      await expect
        .poll(stored)
        .toMatchObject({ slim_sidebar: false, attributes_sections_collapsed: ['attributes'] });

      // Another client writes while the page is open, and the next change of the page keeps it.
      await save({ ...(await stored()), x_other: { a: [1, 2] } });
      await narrow(page).click();
      await expect.poll(stored).toMatchObject({ slim_sidebar: true });
      expect(await stored()).toMatchObject({
        x_other: { a: [1, 2] },
        theme: { color: '#7722aa' },
        attributes_sections_collapsed: ['attributes'],
      });
    });

    test('a dark page is dark before it has started, also in a light system', async ({ page, request }) => {
      const user = await newUser(request, base, mine);
      const data = { settings: { dark_mode: { use_system: false, enabled: true } } };
      const saved = await request.post(settings, { headers: headersOf(user), data });
      expect(saved.status()).toBe(200);
      await page.emulateMedia({ colorScheme: 'light' });
      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await expect(userMenu(page)).toBeVisible();
      await page.route(/\/assets\/.*\.js$/, (route) => route.abort());
      await page.reload();
      await expect(page.getByText('Loading')).toBeVisible();
      await expect(page.locator('html')).toHaveCSS('background-color', 'rgb(18, 24, 28)');
      // The browser takes this one as long as it waits for the styles.
      await expect(page.locator('meta[name=color-scheme]')).toHaveAttribute('content', 'dark');
    });

    test('one save on the settings page stores the changes of all its parts', async ({ page, request }) => {
      const user = await newUser(request, base, [...mine, 'view_user', 'view_group']);
      const own = headersOf(user);
      const stored = async () => (await (await request.get(settings, { headers: own })).json()).settings;
      const data = { settings: { x_other: { a: [1] }, sidebar: { hidden_items: ['later'] } } };
      expect((await request.post(settings, { headers: own, data })).status()).toBe(200);
      await page.goto(`${base}/settings`);
      await signIn(page, user);
      await expect(heading(page)).toHaveText('Settings');
      const part = (name: string) =>
        page.getByRole('navigation', { name: 'Parts of the settings' }).getByRole('link', { name });
      const box = (name: string) => page.getByRole('checkbox', { name, exact: true });
      const goTo = async (name: string) => {
        await part(name).click();
        await page.getByRole('button', { name: 'Save later' }).click();
      };
      const dashboard = page
        .getByRole('navigation', { name: 'Main navigation' })
        .getByRole('link', { name: 'Dashboard' });
      await box('Dashboard').press('Space');
      await expect(dashboard).toHaveCount(0);
      await goTo('Documents');
      await box('Show PDF files with the viewer of your browser').press('Space');
      await goTo('Permissions');
      const owner = page.getByRole('combobox', { name: 'Owner' });
      // The list has namesakes, so the user name stands behind the name.
      await expect(owner).toHaveValue(/^Anna/);
      await owner.fill('admin');
      await page.keyboard.press('Enter');
      await goTo('Notifications');
      await box('Tell me when a file could not be added').press('Space');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(page.getByRole('status').filter({ hasText: /^Saved\.$/ })).toBeVisible();
      expect(await stored()).toMatchObject({
        x_other: { a: [1] },
        sidebar: { hidden_items: ['dashboard', 'later'] },
        document_details: { native_pdf_viewer: true },
        permissions: { default_owner: expect.any(Number) },
        notifications: { consumer_failed: false },
        // The server adds this one, and nobody has decided about the check.
        update_checking: { backend_setting: 'default' },
      });

      await page.reload();
      await expect(box('Tell me when a file could not be added')).not.toBeChecked();
      await expect(dashboard).toHaveCount(0);
      await part('Permissions').click();
      await expect(owner).toHaveValue('admin');
      await part('Documents').click();
      await expect(box('Show PDF files with the viewer of your browser')).toBeChecked();
      // Depaper has no language model yet.
      await expect(page.getByRole('button', { name: /Source of the suggestions$/ })).toHaveCount(0);
    });

    test('a session that ends can begin again in another window', async ({ page, request }) => {
      const user = await newUser(request, base, mine);
      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await expect(userMenu(page)).toBeVisible();
      // A new password ends all sessions of the user.
      user.password = randomBytes(12).toString('hex');
      const change = { headers, data: { password: user.password } };
      expect((await request.patch(`${base}/api/users/${user.id}/`, change)).status()).toBe(200);
      await narrow(page).click();
      const dialog = page.getByRole('alertdialog', { name: 'You are signed out' });
      const opened = page.waitForEvent('popup');
      await dialog.getByRole('button', { name: 'Sign in' }).click();
      const other = await opened;
      const closed = other.waitForEvent('close');
      await signIn(other, user);
      await closed;
      await expect(dialog).toHaveCount(0);
      await expect(page.getByText(/^You are signed in again/)).toBeVisible();
      await expect(page).toHaveURL(`${base}/dashboard`);
      // The page still looks as the user has left it, and the next change is saved.
      const saved = page.waitForResponse((answer) => answer.request().method() === 'POST');
      await wide(page).click();
      expect((await saved).status()).toBe(200);
      await page.reload();
      await expect(narrow(page)).toBeVisible();
    });

    test('a user without the right for the interface gets an explanation and can leave', async ({
      page,
      request,
    }) => {
      const user = await newUser(request, base, []);
      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await expect(page.getByText('view_uisettings')).toBeVisible();
      await page.getByRole('link', { name: 'Sign out' }).click();
      await expect(page.getByText('You are signed out.')).toBeVisible();
    });

    test('the pages have no violation of the accessibility rules, and fit into 320 pixels', async ({
      page,
      request,
    }) => {
      const user = await newUser(request, base, [...mine, 'view_tag']);
      await page.goto(`${base}/dashboard`);
      await signIn(page, user);
      await expect(userMenu(page)).toBeVisible();
      for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme });
        // 640 pixels are a screen of 1280 with a zoom of 200 percent.
        for (const width of [1440, 640, 320]) {
          await page.setViewportSize({ width, height: 800 });
          for (const path of ['dashboard', 'attributes/tags', 'settings']) {
            await page.goto(`${base}/${path}`);
            await expect(heading(page)).toBeVisible();
            expect(await violations(page), `${path}, ${width}, ${colorScheme}`).toEqual([]);
            expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
          }
        }
      }
    });
  });
}

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false, locale: 'de-AT' });

  test('caddy: the sign-in page works, and speaks the language of the browser', async ({ page, request }) => {
    const base = 'https://localhost:9464/paperless';
    const user = await newUser(request, base, mine);
    await page.goto(`${base}/dashboard`);
    await expect(page.locator('html')).toHaveAttribute('lang', 'de');
    await expect(page.getByLabel('Passwort zeigen', { exact: true })).toBeHidden();
    const password = page.getByLabel('Passwort', { exact: true });
    await page.getByLabel('Benutzername').fill(user.username);
    await password.fill('wrong');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('alert')).toBeVisible();
    await expect(page.getByLabel('Benutzername')).toHaveValue(user.username);
    await password.fill(user.password);
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(`${base}/dashboard`);
  });
});

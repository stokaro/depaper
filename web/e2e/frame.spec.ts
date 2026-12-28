import type { Page } from '@playwright/test';
import { pages } from '../src/pages/table.ts';
import { asUser, documentCount, expect, ownDocument, requestsOf, showAs, test } from './test.ts';

/** The table of #52: the address, and the name of the page in the browser tab. */
const addresses = {
  '': 'Dashboard',
  dashboard: 'Dashboard',
  documents: 'Documents',
  'view/1': 'Papers of the house',
  'attributes/tags': 'Tags',
  'attributes/correspondents': 'Correspondents',
  'attributes/documenttypes': 'Document types',
  'attributes/storagepaths': 'Storage paths',
  'attributes/customfields': 'Custom fields',
  savedviews: 'Saved views',
  'share-links': 'Share links',
  'share-links?type=bundles': 'Share links',
  workflows: 'Workflows',
  'ocr-templates': 'OCR templates',
  mail: 'Mail',
  trash: 'Trash',
  settings: 'Settings',
  'settings/notifications': 'Settings',
  config: 'Configuration',
  usersgroups: 'Users and groups',
  tasks: 'Tasks',
  logs: 'Logs',
  '404': 'Nothing is here',
};

const older = {
  attributes: 'attributes/tags',
  tags: 'attributes/tags',
  correspondents: 'attributes/correspondents',
  'correspondents?name=a': 'attributes/correspondents?name=a',
  documenttypes: 'attributes/documenttypes',
  storagepaths: 'attributes/storagepaths',
  customfields: 'attributes/customfields',
  documentproperties: 'attributes/tags',
  'documentproperties?name=a': 'attributes/tags?name=a',
  'documentproperties/correspondents': 'attributes/correspondents',
  'documentproperties/tags?name=a': 'attributes/tags?name=a',
  'documentproperties/constructor': 'attributes/tags',
  'settings/mail': 'mail',
  'settings/usersgroups': 'usersgroups',
  'settings/savedviews': 'savedviews',
  'documents?view=1': 'view/1',
  'tasks?task_id=7': 'tasks?in=id&text=7',
  'view/999': '404',
};

const endsAt = async (page: Page, path: string) => {
  await expect(page).toHaveURL(new RegExp(`/paperless/${path.replace(/[?.]/g, '\\$&')}$`));
  // A test that leaves while the PDF file is loading stops it, and browsers report that as an error.
  if (path.startsWith('documents/')) await expect(page.locator('.page canvas').first()).toBeVisible();
};

test('every address has its page, with its name in the browser tab', async ({ page }) => {
  for (const [address, name] of Object.entries(addresses)) {
    await page.goto(address);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(name);
    await expect(page).toHaveTitle(`${name} – Depaper`);
    await endsAt(page, address || 'dashboard');
  }
});

test('every older address leads to the new one', async ({ page }) => {
  for (const [address, target] of Object.entries(older)) {
    await page.goto(address);
    await endsAt(page, target);
  }
});

// The keyboard on the screen makes the window smaller then. Safari does not know the word, and would write that down.
test('the page asks for a smaller window where the browser can do it', async ({ page, browserName }) => {
  await page.goto('dashboard');
  await expect(page.getByRole('main')).toBeVisible();
  const content = await page.locator('meta[name=viewport]').getAttribute('content');
  expect(content?.includes('interactive-widget=resizes-content')).toBe(browserName !== 'webkit');
});

// Check the issue for each planned page until the last one is ready.
for (const { path, planned } of pages) {
  if (!planned) continue;
  test(`the page at ${path} links to its plan`, async ({ page }) => {
    await page.goto(path);
    await expect(page.getByText('Depaper does not have this function yet. It is planned.')).toBeVisible();
    await expect(page.getByRole('link', { name: /See the plan/ })).toHaveAttribute(
      'href',
      `https://github.com/stokaro/depaper/issues/${planned}`,
    );
  });
}

test('every link of the navigation stays below the path of the server', async ({ page }) => {
  await page.goto('dashboard');
  const navigation = page.getByRole('navigation', { name: 'Main navigation' });
  await expect(navigation.getByRole('link', { name: 'Logs' })).toBeVisible();
  const own = (await navigation.getByRole('link').all()).slice(0, -1);
  expect(own.length).toBeGreaterThan(15);
  for (const link of own) await expect(link).toHaveAttribute('href', /^\/paperless\/[a-z]/);
  await navigation.getByRole('link', { name: 'Documents' }).click();
  await endsAt(page, 'documents');
  await expect(navigation.getByRole('link', { name: 'Documents' })).toHaveAttribute('aria-current', 'page');
  await page.getByRole('link', { name: /to the dashboard/ }).click();
  await endsAt(page, 'dashboard');
});

test.describe('documents', () => {
  test.use({ expectedMessages: [/404/] });

  test('/asn/ opens the document with this serial number', async ({ page, request }) => {
    const id = ownDocument(30);
    await request.patch(`api/documents/${id}/`, { data: { archive_serial_number: 900_000 + id } });
    await page.goto(`asn/${900_000 + id}`);
    await endsAt(page, `documents/${id}/details`);
    // When the next address interrupts the scripts of the preview, Firefox reports an error.
    const preview = page.locator('.textLayer span').first();
    await expect(preview).toBeVisible();
    for (const number of ['999999999', 'x']) {
      await page.goto(`asn/${number}`);
      await endsAt(page, '404');
    }
    await request.patch('api/documents/1950/', { data: { archive_serial_number: 0 } });
    await page.goto('asn/0');
    await endsAt(page, 'documents/1950/details');
    await expect(preview).toBeVisible();
    // A server that ignores the filter sends any document.
    await page.route('**/api/documents/?archive_serial_number=5&*', async (route) =>
      route.continue({ url: route.request().url().replace('archive_serial_number=5&', '') }),
    );
    await page.goto('asn/5');
    await endsAt(page, '404');
  });

  test('an unknown document leads to the same page as an unknown address', async ({ page }) => {
    for (const address of ['documents/999999', 'documents/x', 'documents/999999/notes', 'no-such-page']) {
      await page.goto(address);
      await endsAt(page, '404');
      await expect(
        page.getByText('This address does not exist, or you may not see what is there.'),
      ).toBeVisible();
    }
  });

  test.describe('a document that is hidden from the user', () => {
    test.use({ expectedMessages: [/status of 40[34]/] });

    test('looks like one that does not exist', async ({ page }) => {
      await page.route(requestsOf(900002), (route) => route.fulfill({ status: 404, json: {} }));
      // The server answers 404 here only when there is no such document.
      await page.route('**/api/documents/900002/root/', (route) => route.fulfill({ status: 403, json: {} }));
      await page.goto('documents/900002/details');
      await endsAt(page, '404');
    });
  });

  test('an unknown section leads to the details', async ({ page }) => {
    await page.goto('documents/12');
    await endsAt(page, 'documents/12/details');
    await page.goto('documents/12/unknown?x=1');
    await endsAt(page, 'documents/12/details?x=1');
  });

  test('an old version leads to its document, in the same section', async ({ page }) => {
    await page.route(requestsOf(900001), (route) => route.fulfill({ status: 404, json: {} }));
    await page.route('**/api/documents/900001/root/', (route) => route.fulfill({ json: { root_id: 12 } }));
    await page.goto('documents/900001/notes');
    await endsAt(page, 'documents/12/notes');
  });

  test('the list names each filter of its address that does nothing', async ({ page }) => {
    const unknown = page.getByText('Depaper does not know these filters of the address');
    await page.goto('documents?nope=1&fields=id&sort=title');
    await expect(unknown).toContainText('nope, fields');
    await expect(unknown).not.toContainText('sort');
    await expect(page.locator('[data-document]').first().getByRole('link').first()).toBeVisible();
    await page.goto('documents?sort=title');
    await expect(page.locator('[data-document]').first().getByRole('link').first()).toBeVisible();
    await expect(unknown).toHaveCount(0);
  });

  test('a slow click on a title opens the document', async ({ page }) => {
    await page.goto('documents');
    await page.locator('[data-document]').first().getByRole('link').first().hover();
    await page.mouse.down();
    await page.waitForTimeout(800);
    await page.mouse.up();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
  });

  test('the back button returns to the list with its filter', async ({ page }) => {
    await page.goto('documents?tags__id__all=3&sort=title');
    await expect(documentCount(page)).toContainText('with these filters');
    const found = await documentCount(page).textContent();
    await page.locator('[data-document]').first().getByRole('link').first().click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await page.goBack();
    await endsAt(page, 'documents?tags__id__all=3&sort=title');
    // The address changes a moment before the page, so the other page can still be there.
    await expect(documentCount(page)).toHaveText(found ?? '');
    await expect(page.locator('[data-document]').first()).toBeVisible();
  });

  test('without the right to see correspondents and types have no such fields', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_document', 'change_document', 'view_tag'] });
    const asked: string[] = [];
    page.on('request', (request) => {
      if (/correspondents|document_types/.test(request.url())) asked.push(request.url());
    });
    await page.goto('documents');
    await page.getByRole('radio', { name: 'Table' }).click();
    await expect(page.getByRole('columnheader', { name: /^Tags/ })).toBeVisible();
    for (const name of [/^Correspondent/, /^Type/])
      await expect(page.getByRole('columnheader', { name })).toHaveCount(0);
    await page.getByRole('button', { name: /^Order/ }).click();
    await expect(page.getByRole('menuitemradio', { name: 'Title' })).toBeVisible();
    for (const name of ['Correspondent', 'Type'])
      await expect(page.getByRole('menuitemradio', { name, exact: true })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await page.locator('[data-document]').first().getByRole('link').last().click();
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await expect(page.getByRole('combobox')).toHaveCount(1);
    await expect(page.getByRole('combobox', { name: 'Tags' })).toBeVisible();
    await expect(page.getByRole('alert')).toHaveCount(0);
    expect(asked).toEqual([]);
  });

  test('is loaded once when it opens', async ({ page }) => {
    let requests = 0;
    page.on('request', (request) => {
      if (requestsOf(12).test(request.url())) requests += 1;
    });
    await page.goto('documents/12/details');
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
    await page.waitForLoadState('networkidle');
    expect(requests).toBe(1);
  });

  test('the ID can be copied', async ({ page, context, browserName }) => {
    if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await page.goto('documents/12/details');
    await page.getByRole('button', { name: /^Copy the ID/ }).click();
    await expect(page.getByText(/The ID .12. is in the clipboard/)).toBeVisible();
    if (browserName === 'chromium')
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('12');
  });

  test('a title in Arabic begins at the right, and stays in its place', async ({ page }) => {
    // Short enough for the column with the wider letters of other systems. A longer title is cut at the left.
    const title = 'عقد إيجار 2026';
    await page.route('**/api/documents/**', async (route) => {
      const response = await route.fetch();
      if (!response.headers()['content-type']?.startsWith('application/json')) return route.continue();
      const body = await response.text();
      await route.fulfill({ response, body: body.replaceAll(/"title":"[^"]*"/g, `"title":"${title}"`) });
    });
    await page.goto('documents/12/details');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(title);
    await expect(page).toHaveTitle(`${title} – Depaper`);
    const direction = (name: string) =>
      page.getByRole('textbox', { name }).evaluate((field) => getComputedStyle(field).direction);
    expect(await direction('Title')).toBe('rtl');
    await showAs(page, 'table');
    await page.goto('documents');
    const cell = page.getByRole('rowheader', { name: title }).first().locator('[dir=auto]');
    await expect(cell).toHaveCSS('direction', 'rtl');
    const left = await cell.evaluate((element) => {
      const text = document.createRange();
      text.selectNodeContents(element);
      return text.getBoundingClientRect().left - element.getBoundingClientRect().left;
    });
    expect(Math.abs(left)).toBeLessThan(2);
  });
});

test.describe('a user with fewer rights', () => {
  test('sees only the pages that are open, and is told about the others', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
    await page.goto('trash');
    await endsAt(page, 'dashboard');
    await expect(page.getByText(/You do not have the right to open this page: .Trash/).first()).toBeVisible();
    const navigation = page.getByRole('navigation', { name: 'Main navigation' });
    await expect(navigation.getByRole('link')).toHaveText(['Dashboard', 'Documents', 'Documentation']);

    // The popup goes away. The list behind the bell keeps the message.
    await page.getByRole('button', { name: /Notifications, .1. new/ }).click();
    const list = page.getByRole('dialog', { name: 'Notifications' });
    await expect(list.getByText(/right to open this page/)).toBeVisible();
    await list.getByRole('button', { name: 'Remove all' }).click();
    await expect(list.getByText('No notifications.')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('button', { name: 'Notifications', exact: true })).toBeFocused();
  });

  test('is not offered to change a document', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
    await page.goto('documents/12/details');
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveAttribute('readonly', '');
    await expect(page.getByRole('button', { name: /Save|Show choices|Show calendar|Remove/ })).toHaveCount(0);
  });

  test('is told what is missing when it is the right to use the interface', async ({ page }) => {
    await page.route('**/api/ui_settings/', (route) => route.fulfill({ status: 403, json: {} }));
    await page.goto('documents');
    await expect(page.getByRole('heading', { name: 'You cannot use this page' })).toBeVisible();
    await expect(page.getByText(/view_uisettings/)).toBeVisible();
    await expect(page.getByRole('link', { name: 'Sign out' })).toHaveAttribute(
      'href',
      '/paperless/accounts/logout/',
    );
  });
  test.use({ expectedMessages: [/status of 40[34]/] });
});

test.describe('the bar at the top', () => {
  test('has the title and the logo of the installation, and still names the product', async ({ page }) => {
    await page.route('**/logo/archive.svg', (route) =>
      route.fulfill({
        contentType: 'image/svg+xml',
        body: '<svg xmlns="http://www.w3.org/2000/svg" width="90" height="30"><path d="M0 0h90v30H0z"/></svg>',
      }),
    );
    await asUser(page, { settings: { app_title: 'Family papers', app_logo: '/logo/archive.svg' } });
    await page.goto('documents');
    const brand = page.getByRole('banner').getByRole('link', { name: /Family papers/ });
    await expect(brand).toContainText('Family papers');
    await expect(brand).toContainText('Depaper');
    await expect(brand.locator('img')).toHaveJSProperty('naturalWidth', 90);
    await expect(page).toHaveTitle('Documents – Family papers');
    await brand.click();
    await endsAt(page, 'dashboard');
  });

  for (const width of [1440, 390]) {
    test(`shows a wide logo whole, and shortens only a long title, at ${width} pixels`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.route('**/logo/wide.svg', (route) =>
        route.fulfill({
          contentType: 'image/svg+xml',
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="100"><path d="M0 0h1200v100H0z"/></svg>',
        }),
      );
      // The longest one that the configuration takes.
      const title = 'Papers of the family Example and of their garden';
      expect(title).toHaveLength(48);
      await asUser(page, { settings: { app_title: title, app_logo: '/logo/wide.svg' } });
      await page.goto('dashboard');
      const bar = page.getByRole('banner');
      const logo = bar.locator('img');
      await expect(logo).toBeInViewport({ ratio: 1 });
      const box = await logo.boundingBox();
      if (!box) throw new Error('The logo has no place');
      // Either the picture has its own form, or it keeps it inside of its place.
      expect(await logo.evaluate((image) => getComputedStyle(image).objectFit)).toBe('contain');
      expect(box.width).toBeGreaterThan(90);
      await expect(page).toHaveTitle(`Dashboard – ${title}`);
      await expect(bar.getByRole('button', { name: /your account/ })).toBeInViewport({ ratio: 1 });
      expect(
        await page.evaluate(() => document.documentElement.scrollWidth - innerWidth),
      ).toBeLessThanOrEqual(0);
    });
  }

  test.describe('with a logo that is gone', () => {
    test.use({ expectedMessages: [/404/] });

    test('has the mark and the title', async ({ page }) => {
      await page.route('**/logo/gone.svg', (route) => route.fulfill({ status: 404 }));
      await asUser(page, { settings: { app_title: 'Family papers', app_logo: '/logo/gone.svg' } });
      await page.goto('dashboard');
      const brand = page.getByRole('banner').getByRole('link', { name: /Family papers/ });
      await expect(brand.locator('img')).toHaveCount(0);
      await expect(brand.locator('svg')).toBeVisible();
      await expect(brand).toContainText('Family papers');
    });
  });

  test('opens the account, the settings and the help about the keyboard', async ({ page }) => {
    await page.goto('dashboard');
    const menu = page.getByRole('button', { name: /Anna.*your account/ });
    await menu.focus();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    const account = page.getByRole('dialog', { name: 'Your account' });
    await expect(account.getByRole('textbox', { name: 'First name' })).toHaveValue('Anna');
    await account.getByRole('button', { name: 'Cancel' }).click();
    await menu.click();
    await page.getByRole('menuitem', { name: 'Keyboard' }).click();
    await expect(page.getByRole('dialog', { name: 'Keyboard' })).toBeVisible();
    await page.keyboard.press('Escape');
    await menu.click();
    await page.getByRole('menuitem', { name: 'Settings' }).click();
    await endsAt(page, 'settings');
  });

  test('has no settings without the right to change them', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings'], first_name: '' });
    await page.goto('dashboard');
    await page.getByRole('button', { name: /anna/ }).click();
    await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Settings' })).toHaveCount(0);
  });

  test('greets the user once after the sign-in', async ({ page, context }) => {
    const url = new URL('/', test.info().project.use.baseURL).href;
    await context.addCookies([{ name: 'depaper_notice', value: 'signed-in', url }]);
    await page.goto('dashboard');
    await expect(page.getByText(/Hello .Anna., you are signed in/)).toBeVisible();
    expect((await context.cookies()).filter(({ name }) => name === 'depaper_notice')).toEqual([]);
  });
});

test('the keyboard reaches the content at once, and each new page begins at its content', async ({
  page,
  browserName,
}) => {
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  // Safari goes to links only with this combination.
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('main')).toBeFocused();
  await endsAt(page, 'dashboard#content');
  const documents = page.getByRole('navigation').getByRole('link', { name: 'Documents' });
  await documents.focus();
  await page.keyboard.press('Enter');
  // This page has a better place for the keyboard, see #54.
  await expect(page.getByRole('searchbox', { name: 'Title and content' })).toBeFocused();
  await page.getByRole('navigation').getByRole('link', { name: 'Workflows' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Workflows' })).toBeVisible();
  await expect(page.locator('main')).toBeFocused();
});

test('something is there before the scripts and the first answer', async ({ page }) => {
  const held: (() => void)[] = [];
  await page.route('**/api/ui_settings/', async (route) => {
    await new Promise<void>((done) => held.push(done));
    await route.continue();
  });
  await page.route('**/assets/start-*.js', async (route) => {
    await new Promise<void>((done) => held.push(done));
    await route.continue();
  });
  const loading = page.getByRole('status').filter({ hasText: 'Loading' });
  await page.goto('dashboard', { waitUntil: 'commit' });
  await expect(loading).toBeVisible();
  // A browser draws nothing before it has the styles.
  await expect(loading).not.toHaveCSS('padding-top', '0px');
  const { x, y } = (await loading.boundingBox()) ?? {};
  await expect.poll(() => held.length).toBe(1);
  held[0]?.();
  // The script runs now and asks who the user is.
  await expect.poll(() => held.length).toBe(2);
  await expect(loading).toBeVisible();
  expect(await loading.boundingBox()).toMatchObject({ x, y });
  held[1]?.();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(loading).toHaveCount(0);
});

test.describe('without scripts', () => {
  test.use({ javaScriptEnabled: false });
  test('the page says what it needs and does not load for ever', async ({ page }) => {
    await page.goto('dashboard');
    // A search by text skips everything in this element.
    await expect(page.locator('noscript p').first()).toBeVisible();
    await expect(page.getByText('Loading')).toBeHidden();
  });
});

import { expect, type Page, test } from '@playwright/test';
import { violations } from '../e2e/violations.ts';

const password = process.env.DEPAPER_TEST_PASSWORD ?? '';

/** The places of dev/proxies/compose.yaml. `prefix` stands in front of the names of the cookies. */
const places = [
  { name: 'without a proxy', origin: 'http://localhost:9480', path: '', prefix: '' },
  ...Object.entries({ nginx: 9443, traefik: 9453, caddy: 9463 }).flatMap(([proxy, port]) => [
    { name: `${proxy}, a host`, origin: `https://localhost:${port}`, path: '', prefix: '' },
    { name: `${proxy}, a path`, origin: `https://localhost:${port + 1}`, path: '/paperless', prefix: 'a_' },
    {
      name: `${proxy}, a path that it removes`,
      origin: `https://localhost:${port + 2}`,
      path: '/paperless',
      prefix: 'a_',
    },
  ]),
];

/** Collects everything that a user would not see but that is wrong. */
function watch(page: Page): string[] {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(error.message));
  page.on('response', (response) => {
    if (response.status() >= 400) problems.push(`${response.status()} ${response.url()}`);
  });
  return problems;
}

/** Fills in the form with the keyboard only. */
async function signIn(page: Page, secret = password): Promise<void> {
  await expect(page.getByLabel('User name')).toBeFocused();
  await page.keyboard.type('admin');
  await page.keyboard.press('Tab');
  await page.keyboard.type(secret);
  await page.keyboard.press('Enter');
}

/** The button with the name of the user. Only the interface has it, not the sign-in page. */
const userMenu = (page: Page, name = 'admin') =>
  page.getByRole('banner').getByRole('button', { name: new RegExp(`^.${name}.`) });

/** Sends a request with the session, as the interface does. */
async function send(page: Page, address: string, body: unknown, token = '') {
  return page.evaluate(
    async ([url, content, csrf]) => {
      const answer = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-CSRFToken': csrf },
        body: content,
      });
      return { status: answer.status, body: await answer.json() };
    },
    [address, JSON.stringify(body), token] as const,
  );
}

for (const { name, origin, path, prefix } of places) {
  test.describe(name, () => {
    const base = `${origin}${path}`;
    const settings = `${base}/api/ui_settings/`;
    const cookie = async (page: Page, cookieName: string) =>
      (await page.context().cookies(base)).find((candidate) => candidate.name === prefix + cookieName);

    test('a user signs in, works and signs out', async ({ page }) => {
      const problems = watch(page);
      await page.goto(`${base}/dashboard?from=mail`);
      await expect(page).toHaveURL(`${base}/accounts/login/?next=${path}/dashboard%3Ffrom%3Dmail`);
      expect(await cookie(page, 'sessionid')).toBeUndefined();
      await signIn(page);
      await expect(page).toHaveURL(`${base}/dashboard?from=mail`);
      await expect(userMenu(page)).toBeVisible();

      const session = await cookie(page, 'sessionid');
      if (!session) throw new Error('there is no session');
      // PAPERLESS_COOKIE_SECURE is on in the installation with the path.
      expect(session).toMatchObject({ httpOnly: true, sameSite: 'Lax', path: '/', secure: prefix !== '' });
      const token = (await cookie(page, 'csrftoken'))?.value;
      const read = (address: string) => page.evaluate(async (url) => (await fetch(url)).json(), address);
      expect(await send(page, settings, { settings: { seen: name } }, token)).toMatchObject({ status: 200 });
      expect((await read(settings)).settings.seen).toBe(name);

      // A link of the server leads to the same address.
      const types = `${base}/api/document_types/`;
      for (const number of [1, 2]) {
        const type = { name: `${name} ${test.info().project.name} ${number}` };
        expect(await send(page, types, type, token)).toMatchObject({ status: 201 });
      }
      expect((await read(`${types}?page_size=1`)).next).toBe(`${types}?page=2&page_size=1`);

      // A form of the interface has the token in a field, and the browser saves the answer.
      const saving = page.waitForEvent('download');
      const fields = { csrfmiddlewaretoken: token ?? '', all: 'true', filters: '{}' };
      await page.evaluate(
        ([address, values]) => {
          const form = document.createElement('form');
          Object.assign(form, { method: 'post', action: address });
          for (const [name, value] of Object.entries(values))
            form.append(Object.assign(document.createElement('input'), { name, value }));
          document.body.append(form);
          form.submit();
          form.remove();
        },
        [`${base}/api/documents/bulk_download/`, fields] as const,
      );
      expect((await saving).suggestedFilename()).toBe('documents.zip');

      // The icon and each script came from the right place, and no policy was in the way.
      expect(await page.locator('base').getAttribute('href')).toBe(`${path}/`);
      expect(problems).toEqual([]);
      const isSmall = await page.evaluate(() =>
        performance
          .getEntriesByType('resource')
          .filter((entry): entry is PerformanceResourceTiming => /\.(css|js)$/.test(entry.name))
          .filter(({ decodedBodySize }) => decodedBodySize > 5000)
          .map(({ encodedBodySize, decodedBodySize }) => encodedBodySize < decodedBodySize / 2),
      );
      expect(isSmall).toContain(true);
      expect(isSmall).not.toContain(false);

      await userMenu(page).click();
      await expect(page.getByText(/^Signed in as .admin.$/)).toBeVisible();
      await page.getByRole('menuitem', { name: 'Sign out' }).click();
      await expect(page).toHaveURL(`${base}/accounts/login/?loggedout=1`);
      await expect(page.getByText('You are signed out.')).toBeVisible();
      expect(await cookie(page, 'sessionid')).toBeUndefined();

      // The page that the user has left does not come back from a cache.
      await page.goBack();
      await expect(page).toHaveURL(`${base}/accounts/login/?next=${path}/dashboard%3Ffrom%3Dmail`);

      // Somebody else has kept the cookie.
      await page.context().addCookies([session]);
      expect((await page.request.get(settings)).status()).toBe(401);
    });

    test('the home screen gets the address, the title and the icons of this installation', async ({
      page,
      request,
    }) => {
      const read = async (address: string) => {
        const answer = await request.get(address);
        expect(answer.status(), address).toBe(200);
        return answer;
      };
      // Nobody is signed in.
      const answer = await read(`${base}/manifest.webmanifest`);
      expect(answer.headers()['content-type']).toBe('application/manifest+json');
      const { icons, ...manifest } = await answer.json();
      expect(manifest).toMatchObject({ name: 'Depaper', start_url: `${path}/`, scope: `${path}/` });
      expect(icons).toHaveLength(3);
      for (const { src } of icons) {
        const icon = await read(`${origin}${src}`);
        expect(icon.headers()['content-type']).toBe('image/png');
      }

      const problems = watch(page);
      await page.goto(`${base}/dashboard`);
      await signIn(page);
      await expect(userMenu(page)).toBeVisible();
      for (const rel of ['manifest', 'apple-touch-icon']) {
        const link = page.locator(`link[rel=${rel}]`);
        await read(await link.evaluate((element: HTMLLinkElement) => element.href));
      }
      if (test.info().project.name === 'chromium') {
        // The browser reads it itself, with the policy of the page.
        const session = await page.context().newCDPSession(page);
        const found = await session.send('Page.getAppManifest');
        expect(found.url).toBe(`${base}/manifest.webmanifest`);
        expect(found.errors).toEqual([]);
        expect(JSON.parse(found.data ?? '')).toMatchObject({ name: 'Depaper' });
      }
      expect(problems).toEqual([]);
    });

    test('a link with a foreign address leads to the first page', async ({ page }) => {
      await page.goto(`${base}/accounts/login/?next=https://evil.test/`);
      await signIn(page);
      await expect(page).toHaveURL(`${base}/dashboard`);
    });

    test('a page on another port cannot change anything', async ({ page }) => {
      await page.goto(`${base}/`);
      await signIn(page);
      await expect(userMenu(page)).toBeVisible();
      const token = (await cookie(page, 'csrftoken'))?.value ?? '';
      // A browser counts every port of a host as the same site, so it sends the cookies.
      const others = ['http://localhost:9481', 'https://localhost:9443', 'https://localhost:9463'];
      const foreign = others.find(
        (other) => other.startsWith(origin.split('//')[0] ?? '') && other !== origin,
      );
      await page.goto(`${foreign}/licenses/core-js.txt`);
      const answer = page.waitForResponse(settings);
      await page.evaluate(
        ([url, csrf]) => {
          const body = new URLSearchParams({ settings: '{"seen":"attack"}', csrfmiddlewaretoken: csrf });
          return fetch(url, { method: 'POST', mode: 'no-cors', credentials: 'include', body }).catch(
            () => {},
          );
        },
        [settings, token] as const,
      );
      // Without the cookies it would be 401.
      expect((await answer).status()).toBe(403);
    });
  });
}

test('the sign-in page has no violation of the accessibility rules', async ({ page }) => {
  const pages = 'http://localhost:9480/accounts';
  for (const colorScheme of ['light', 'dark'] as const) {
    for (const width of [1440, 390]) {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width, height: 844 });
      await page.goto(`${pages}/login/?loggedout=1`);
      expect(await violations(page)).toEqual([]);
      await page.getByRole('textbox', { name: 'User name' }).fill('nobody');
      await page.getByLabel('Password', { exact: true }).fill('wrong');
      await page.getByRole('button', { name: 'Sign in' }).click();
      await expect(page.getByRole('alert')).toBeVisible();
      expect(await violations(page)).toEqual([]);
      await page.goto(`${pages}/account_inactive/`);
      expect(await violations(page)).toEqual([]);
    }
  }
});

const hosts = Object.entries({ nginx: 9443, traefik: 9453, caddy: 9463 });

for (const [proxy, port] of hosts) {
  const address = `https://localhost:${port}/`;

  test(`${proxy}: a visitor cannot avoid the limit for tokens`, async ({ request }) => {
    const statuses: number[] = [];
    for (let number = 1; number <= 5; number += 1) {
      const answer = await request.post(`${address}api/token/`, {
        data: { username: 'nobody', password: 'wrong' },
        headers: { 'X-Forwarded-For': `198.51.100.${number}` },
      });
      statuses.push(answer.status());
    }
    expect(statuses.at(-1)).toBe(429);
  });

  test(`${proxy}: a visitor cannot choose the host or the protocol`, async ({ request }) => {
    const headers = { 'X-Forwarded-Host': 'evil.test', 'X-Forwarded-Proto': 'http' };
    const answer = await request.get(`${address}accounts/login/`, { headers });
    expect(answer.status()).toBe(200);
  });

  // Caddy answers another name itself.
  if (proxy !== 'caddy') {
    test(`${proxy}: another host name is refused`, async ({ request }) => {
      const headers = { Host: 'evil.test' };
      const answer = await request.get(`${address}accounts/login/`, { headers });
      expect(answer.status()).toBe(400);
    });
  }
}

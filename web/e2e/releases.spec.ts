import type { Page } from '@playwright/test';
import { asUser, expect, test } from './test.ts';

const current = { depaper_version: '0.2.0', version: '3.6.3' };
const button = (page: Page) => page.getByRole('button', { name: /Version .*0\.[23]\.0/ });
const notes = (page: Page) => page.getByRole('dialog', { name: 'About Depaper' });
const notice = (page: Page) => page.getByRole('button', { name: 'Dismiss the update notice' });

async function releases(page: Page) {
  const calls = { checks: 0, notes: 0, outside: [] as string[] };
  page.on('request', (request) => {
    if (request.url().startsWith('https:')) calls.outside.push(request.url());
  });
  await page.route('**/api/remote_version/', (route) => {
    calls.checks += 1;
    return route.fulfill({ json: { version: 'v0.3.0', update_available: true } });
  });
  await page.route('**/api/release_notes/**', (route) => {
    calls.notes += 1;
    const release = {
      version: 'v0.2.0',
      name: 'Page editor',
      published_at: '2026-03-01T00:00:00Z',
      html_url: 'https://other.invalid/project',
      body_html:
        '<p onclick="window.openedNote = true">Save a page</p><form><input></form>' +
        '<script>window.openedNote = true</script><img src="https://other.invalid/picture">' +
        '<style>body{display:none}</style><iframe src="https://other.invalid/embed"></iframe>' +
        '<a href="javascript:bad">Unsafe</a><a href="https://example.org/help">Read more</a>',
    };
    return route.fulfill({ json: { ...current, releases: [release], stars: null } });
  });
  return calls;
}

test('the first visit and a refusal keep both requests off, including on reload', async ({ page }) => {
  const calls = await releases(page);
  const stored = await asUser(page, { ofServer: current });
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
  await button(page).click();
  await expect(notes(page)).toContainText('GitHub');
  await expect(notes(page)).toContainText('3.6.3');
  await notes(page).getByRole('button', { name: 'No', exact: true }).click();
  await expect.poll(() => stored.settings.update_checking).toEqual({ enabled: false });
  await page.reload();
  await button(page).click();
  await expect(notes(page)).toContainText('Update checks are off');
  expect(calls).toEqual({ checks: 0, notes: 0, outside: [] });
});

test('one check on consent, and only safe content in the release notes', async ({ page }) => {
  const calls = await releases(page);
  await asUser(page, { ofServer: current });
  await page.goto('dashboard');
  await button(page).click();
  await notes(page).getByRole('button', { name: 'Yes', exact: true }).click();
  const dialog = notes(page);
  await dialog.getByText('Save a page').click();
  await expect(dialog.getByText('Installed', { exact: true })).toBeVisible();
  await expect(dialog.locator('style, script, iframe, form, input, img, [onclick]')).toHaveCount(0);
  await expect(dialog.getByRole('link', { name: 'Unsafe' })).toHaveCount(0);
  const link = dialog.getByRole('link', { name: 'Read more' });
  await expect(link).toHaveAttribute('target', '_blank');
  await expect(link).toHaveAttribute('rel', /noreferrer/);
  expect(await page.evaluate(() => 'openedNote' in window)).toBe(false);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('link', { name: /v0\.3\.0/ })).toHaveAttribute(
    'href',
    'https://github.com/stokaro/depaper/releases/tag/v0.3.0',
  );
  await button(page).click();
  await expect(dialog.getByText('Save a page')).toBeVisible();
  expect(calls).toEqual({ checks: 1, notes: 1, outside: [] });
});

for (const [server, user, enabled] of [
  [false, null, false],
  [true, null, true],
  [false, true, true],
  [true, false, false],
] as const) {
  test(`server ${server} and user ${user} decide the check`, async ({ page }) => {
    const calls = await releases(page);
    await asUser(page, {
      settings: { update_checking: { backend_setting: server, enabled: user } },
      ofServer: current,
    });
    await page.goto('dashboard');
    await button(page).click();
    const dialog = notes(page);
    await expect(dialog).toContainText(enabled ? 'Page editor' : 'Update checks are off');
    await expect(dialog.getByRole('button', { name: 'Yes', exact: true })).toHaveCount(0);
    expect(calls.checks).toBe(Number(enabled));
    expect(calls.notes).toBe(Number(enabled));
  });
}

test('a transferred preference and each change of build give one notice', async ({ page }) => {
  const build = { ...current };
  const stored = await asUser(page, {
    ofServer: build,
    settings: { whats_new: { last_seen_version: '3.6.3' } },
  });
  await page.goto('dashboard');
  await notice(page).click();
  await expect.poll(() => stored.settings.whats_new).toEqual({ last_seen_version: '0.2.0' });
  await page.reload();
  await expect(button(page)).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
  build.depaper_version = '0.3.0';
  await page.reload();
  await expect(notice(page)).toBeVisible();
  await button(page).click();
  await expect.poll(() => stored.settings.whats_new).toEqual({ last_seen_version: '0.3.0' });
  await page.reload();
  await expect(button(page)).toBeVisible();
  await expect(notice(page)).toHaveCount(0);
});

test('a late first visit keeps the settings another client just saved', async ({ page }) => {
  const stored = await asUser(page, { ofServer: current });
  let visits = 0;
  await page.route(/\/api\/ui_settings\/(first_visit\/)?$/, async (route) => {
    if (route.request().method() === 'POST') {
      visits += 1;
      stored.settings = { seen: 'other', whats_new: { extra: 7 } };
    }
    await route.fallback();
  });
  await page.goto('dashboard');
  await expect.poll(() => stored.settings.whats_new).toMatchObject({ last_seen_version: '0.2.0' });
  expect(stored.settings).toEqual({ seen: 'other', whats_new: { extra: 7, last_seen_version: '0.2.0' } });
  expect(visits).toBe(1);
});

test('a phone checks at startup even before opening the navigation', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const calls = await releases(page);
  const stored = await asUser(page, {
    ofServer: current,
    settings: { update_checking: { enabled: true } },
  });
  await page.goto('dashboard');
  await expect.poll(() => calls.checks).toBe(1);
  expect(calls.notes).toBe(0);
  await expect.poll(() => stored.settings.whats_new).toEqual({ last_seen_version: '0.2.0' });
  await page.getByRole('button', { name: 'Open the navigation' }).click();
  await button(page).click();
  await expect(notes(page)).toContainText('Page editor');
  expect(calls.checks).toBe(1);
});

test('the running release stays visible beyond thirty newer releases', async ({ page }) => {
  await asUser(page, { ofServer: current, settings: { update_checking: { enabled: true } } });
  const calls = await releases(page);
  const requests: string[] = [];
  await page.route('**/api/release_notes/**', (route) => {
    const query = new URL(route.request().url()).searchParams;
    const latest = query.has('since');
    requests.push(latest ? 'range' : 'running');
    const items = Array.from({ length: latest ? 30 : 1 }, (_, n) => ({
      version: latest ? 'v0.2.' + (30 - n) : 'v0.2.0',
      name: 'A release',
      body_html: '<p>New notes</p>',
      html_url: 'https://example.org',
      published_at: '2026-03-01T00:00:00Z',
    }));
    return route.fulfill({ json: { ...current, stars: null, releases: items } });
  });
  await page.goto('dashboard');
  await button(page).click();
  await expect(notes(page).getByText('New notes').first()).toBeVisible();
  await expect(notes(page).getByText('Installed', { exact: true })).toBeVisible({ timeout: 2000 });
  expect(requests).toEqual(['range', 'running']);
  expect(calls.checks).toBe(1);
});

test('the next visit can recover from an empty notes response', async ({ page }) => {
  await asUser(page, { ofServer: current, settings: { update_checking: { enabled: true } } });
  const calls = await releases(page);
  await page.route(
    '**/api/release_notes/**',
    (route) => route.fulfill({ json: { ...current, stars: null, releases: [] } }),
    { times: 1 },
  );
  await page.goto('dashboard');
  await button(page).click();
  await expect(notes(page)).toContainText('Release notes are unavailable');
  await page.keyboard.press('Escape');
  await button(page).click();
  await expect(notes(page)).toContainText('Page editor', { timeout: 2000 });
  expect(calls.checks).toBe(1);
});

test('an available update fits the folded navigation', async ({ page }) => {
  await asUser(page, {
    ofServer: current,
    settings: { slim_sidebar: true, update_checking: { enabled: true } },
  });
  await releases(page);
  await page.goto('dashboard');
  const link = page.getByRole('link', { name: /Update available/ });
  await expect(link).toBeVisible();
  expect(await link.evaluate((element) => element.clientHeight)).toBeLessThan(56);
  await expect(link).toHaveAttribute('rel', /noreferrer/);
});

test('without a right to save, the update dialog explains the restriction', async ({ page }) => {
  await asUser(page, { ofServer: current, permissions: ['view_uisettings', 'view_document'] });
  const calls = await releases(page);
  await page.goto('dashboard');
  await button(page).click();
  await expect(notes(page)).toContainText('You do not have the right to save settings.', { timeout: 2000 });
  expect(calls.checks).toBe(0);
});

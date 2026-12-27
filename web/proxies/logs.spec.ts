import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { headers, headersOf, newUser, signIn } from './users.ts';

/** The page of the log files with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
/** Caddy, in front of the same server. */
const behindProxy = 'https://localhost:9463';
const area = (page: Page) => page.getByRole('region', { name: /^Lines of \W*paperless\.log/ });

test('staff sees the reason of a failure without an action', async ({ page, request }) => {
  const user = await newUser(request, base, ['view_uisettings', 'change_uisettings']);
  const staff = await request.patch(`${base}/api/users/${user.id}/`, { headers, data: { is_staff: true } });
  expect(staff.status()).toBe(200);
  await page.goto(`${base}/logs`);
  await signIn(page, user);
  await expect(page).toHaveURL(/\/logs$/);
  await expect(area(page)).toBeVisible();

  // Programs such as fail2ban need the address of the visitor, and not the one of the proxy.
  const name = `nobody-${randomBytes(4).toString('hex')}`;
  const wrong = headersOf({ id: 0, username: name, password: 'wrong' });
  const refused = await request.get(`${behindProxy}/api/ui_settings/`, { headers: wrong });
  expect(refused.status()).toBe(401);
  const line = area(page).getByText(name);
  await expect(line).toBeInViewport({ timeout: 10_000 });
  await expect(line).toHaveText(
    /\[INFO\] \[paperless\.auth\] Login failed for user `[\w-]+` from (?:private )?IP `[\da-f.:]+`\.$/,
  );

  const answer = page.waitForResponse(/\/api\/logs\/paperless\/\?limit=100$/);
  await page.getByRole('button', { name: /Lines$/ }).click();
  await page.getByRole('option', { name: '100', exact: true }).click();
  expect((await (await answer).json()).length).toBeLessThanOrEqual(100);
  await expect(area(page).getByText(name)).toHaveCount(1);
});

test('the right to watch the system is not enough', async ({ page, request }) => {
  const user = await newUser(request, base, ['view_uisettings', 'view_system_monitoring']);
  await page.goto(`${base}/logs`);
  await signIn(page, user);
  await expect(page).toHaveURL(/\/dashboard$/);
  const answer = await request.get(`${base}/api/logs/`, { headers: headersOf(user) });
  expect(answer.status()).toBe(403);
});

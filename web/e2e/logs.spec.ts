import type { Page } from '@playwright/test';
import { asUser, expect, test } from './test.ts';

/** The page of the log files (#489). dev/logs.ts has the lines, if a test does not bring its own. */

const area = (page: Page, file = 'paperless.log') =>
  page.getByRole('region', { name: new RegExp(`^Lines of \\W*${file}`) });
const toEnd = (page: Page) => page.getByRole('button', { name: 'Go to the newest line' });
const tab = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Logs' }).getByRole('link', { name });
const place = (page: Page) =>
  area(page).evaluate(({ scrollTop, scrollHeight, clientHeight }) => ({
    top: scrollTop,
    toEnd: Math.round(scrollHeight - clientHeight - scrollTop),
  }));
/** The page asks every five seconds. */
const round = 5000;

const line = (number: number) =>
  `[2026-12-27 10:00:00,000] [INFO] [paperless.tasks] number ${String(number).padStart(5, '0')}`;
const linesFrom = (first: number, count: number) =>
  Array.from({ length: count }, (_, index) => line(first + index));

/** A log of its own for a test. The test changes `lines`, and reads `limits`, the numbers in the requests. */
async function ownLog(page: Page, lines: string[]) {
  const log = { lines, limits: [] as number[], status: 200 };
  await page.clock.install();
  await page.route('**/api/logs/', (route) => route.fulfill({ json: ['paperless'] }));
  await page.route('**/api/logs/paperless/?*', async (route) => {
    const limit = Number(new URL(route.request().url()).searchParams.get('limit'));
    log.limits.push(limit);
    if (log.status !== 200) return route.fulfill({ status: log.status, json: { detail: 'No.' } });
    return route.fulfill({ json: log.lines.slice(-limit) });
  });
  return log;
}

test('the newest line is in sight, and each file has a tab', async ({ page }) => {
  await page.goto('logs');
  await expect(area(page).getByText('waiting for work')).toBeInViewport();
  await expect(tab(page, 'paperless.log')).toHaveAttribute('aria-current', 'page');
  await expect(toEnd(page)).toHaveCount(0);
  await tab(page, 'mail.log').click();
  await expect(page).toHaveURL(/logs\?log=mail$/);
  await expect(area(page, 'mail.log')).toHaveText(/3 mails wait for their import$/);
  // A log that has no file yet, for example from a bookmark.
  await page.goto('logs?log=celery');
  await expect(page.getByText('This log has no lines yet.')).toBeVisible();
});

test('each level has a color, and the lines of a trace have the one of their message', async ({ page }) => {
  await page.goto('logs');
  const colorOf = (words: string) =>
    area(page)
      .getByText(words)
      .last()
      .evaluate((element) => {
        const { color, backgroundColor } = getComputedStyle(element);
        return `${color} on ${backgroundColor}`;
      });
  const words = [
    'the tag "Garden" fits',
    'a task succeeded',
    'Login failed',
    'cannot read the file',
    'the disk is full',
  ];
  const colors = await Promise.all(words.map(colorOf));
  expect(new Set(colors).size).toBe(words.length);
  await expect(area(page).getByText('cannot read the file')).toContainText('the file has 0 bytes');
  // Long names wrap.
  expect(await area(page).evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);
});

test('a new line appears without an action, and only the end of the file is read again', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 6000));
  await page.goto('logs');
  await expect(area(page).getByText('number 05999')).toBeInViewport();
  await expect(area(page).getByText(/number/)).toHaveCount(5000);
  log.lines = linesFrom(0, 6003);
  await page.clock.runFor(round);
  await expect(area(page).getByText('number 06002')).toBeInViewport();
  await expect(area(page).getByText(/number/)).toHaveCount(5000);
  expect(log.limits).toEqual([5000, 200]);
  // More than the end. Then the page reads everything.
  log.lines = linesFrom(0, 7000);
  await page.clock.runFor(round);
  await expect(area(page).getByText('number 06999')).toBeInViewport();
  expect(log.limits).toEqual([5000, 200, 200, 5000]);
});

test('nothing moves while somebody reads, and a button leads to the end', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 5000));
  await page.goto('logs');
  await expect(area(page).getByText('number 04999')).toBeInViewport();
  await area(page).evaluate((element) => element.scrollBy({ top: -3000 }));
  await expect(toEnd(page)).toBeVisible();
  const before = await place(page);
  // The oldest lines fall out of the limit, and then the file turns over.
  for (const lines of [linesFrom(0, 5100), linesFrom(5100, 40)]) {
    log.lines = lines;
    const asked = log.limits.length;
    await page.clock.runFor(round);
    await expect.poll(() => log.limits.length).toBeGreaterThan(asked);
    await page.waitForLoadState('networkidle');
  }
  expect(await place(page)).toEqual(before);
  await expect(area(page).getByText('number 00000')).toHaveCount(1);
  await toEnd(page).click();
  await expect(area(page).getByText('number 05139')).toBeInViewport();
  await expect(toEnd(page)).toHaveCount(0);
  await expect(area(page)).toBeFocused();
  // Firefox has parts of a pixel here.
  expect(Math.abs((await place(page)).toEnd)).toBeLessThan(2);
});

test('whoever reads down to the end sees each new line, and then follows again', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 500));
  await page.goto('logs');
  await area(page).evaluate((element) => element.scrollBy({ top: -500 }));
  await expect(toEnd(page)).toBeVisible();
  log.lines = linesFrom(0, 600);
  await page.clock.runFor(round);
  await expect.poll(() => log.limits.length).toBeGreaterThan(1);
  await expect(area(page).getByText('number 00500')).toHaveCount(0);
  await area(page).evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
  // The new lines are below, and the last line before them has not moved.
  await expect(area(page).getByText('number 00599')).toHaveCount(1);
  await expect(area(page).getByText('number 00499')).toBeInViewport();
  await expect(area(page).getByText('number 00599')).not.toBeInViewport();
  await area(page).evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
  await expect(toEnd(page)).toHaveCount(0);
  log.lines = linesFrom(0, 601);
  await page.clock.runFor(round);
  await expect(area(page).getByText('number 00600')).toBeInViewport();
});

test('many new lines at once are there once, also with 100 lines', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 1000));
  await page.goto('logs?limit=100');
  await expect(area(page).getByText('number 00999')).toBeInViewport();
  expect(log.limits).toEqual([100]);
  await area(page).evaluate((element) => element.scrollBy({ top: -500 }));
  await expect(toEnd(page)).toBeVisible();
  for (const count of [1080, 1900]) {
    log.lines = linesFrom(0, count);
    const asked = log.limits.length;
    await page.clock.runFor(round);
    await expect.poll(() => log.limits.length).toBeGreaterThan(asked);
    await page.waitForLoadState('networkidle');
    await area(page).evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
    // Those that the limit has left out in between are the only ones that are not there.
    await expect(area(page).getByText(`number 0${count - 1}`)).toHaveCount(1);
  }
  const texts = await area(page)
    .getByText(/number/)
    .allTextContents();
  expect(new Set(texts).size).toBe(texts.length);
});

test('lines that can be missing have a mark, and nothing jumps', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 1000));
  await page.goto('logs');
  await area(page).evaluate((element) => element.scrollBy({ top: -500 }));
  await expect(toEnd(page)).toBeVisible();
  // The file turns over, and nobody has seen its last twenty lines.
  log.lines = linesFrom(1020, 90);
  await page.clock.runFor(round);
  await expect.poll(() => log.limits.length).toBeGreaterThan(2);
  await page.waitForLoadState('networkidle');
  await area(page).evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
  const mark = area(page).getByText('Some lines may be missing here.');
  await expect(mark).toHaveCount(1);
  await expect(area(page).getByText('number 00999')).toBeInViewport();
  await expect(area(page).getByText('number 01109')).toHaveCount(1);
  await expect(area(page).getByText('number 01109')).not.toBeInViewport();
  await toEnd(page).click();
  await expect(area(page).getByText('number 01109')).toBeInViewport();
  await expect(mark).toHaveCount(0);
});

test('the number of lines and the switch', async ({ page }) => {
  const log = await ownLog(page, linesFrom(0, 300));
  await page.goto('logs');
  await page.getByRole('button', { name: /Lines$/ }).click();
  await page.getByRole('option', { name: '100', exact: true }).click();
  await expect(page).toHaveURL(/logs\?limit=100$/);
  await expect(area(page).getByText(/number/)).toHaveCount(100);
  await expect(area(page).getByText('number 00299')).toBeInViewport();
  expect(log.limits.at(-1)).toBe(100);
  await page.getByRole('checkbox', { name: 'Load new lines every five seconds' }).press('Space');
  const asked = log.limits.length;
  await page.clock.runFor(4 * round);
  expect(log.limits).toHaveLength(asked);
});

test.describe('without an answer', () => {
  test.use({ expectedMessages: [/403/] });

  test('an empty file and a file that cannot be read', async ({ page }) => {
    const log = await ownLog(page, []);
    await page.goto('logs');
    await expect(page.getByText('This file is empty.')).toBeVisible();
    log.lines = linesFrom(0, 300);
    await page.clock.runFor(round);
    await expect(area(page).getByText('number 00299')).toBeInViewport();
    // The lines stay when the next question fails.
    const top = () => area(page).evaluate((element) => element.getBoundingClientRect().top);
    const before = await top();
    log.status = 403;
    await page.clock.runFor(round);
    await expect(page.getByRole('alert')).toContainText('No.');
    expect(await top()).toBe(before);
    await expect(area(page).getByText('number 00299')).toBeVisible();
    log.status = 200;
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('alert')).toHaveCount(0);
  });
});

test('only staff finds the page, and no right takes its place', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_system_monitoring'] });
  await page.goto('logs');
  await expect(page).toHaveURL(/dashboard$/);
  await expect(page.getByRole('alertdialog')).toContainText(
    /You do not have the right to open this page: \W*Logs/,
  );
  await expect(page.getByRole('navigation').getByRole('link', { name: 'Logs' })).toHaveCount(0);
});

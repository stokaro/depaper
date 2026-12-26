import { randomBytes } from 'node:crypto';
import { parseDate } from '@internationalized/date';
import { expect, type Page, test } from '@playwright/test';
import { daysFor } from '../src/documents/filters/days.ts';
import { type PeriodName, periodNames, periods } from '../src/documents/filters/query.ts';
import { Archive } from './archive.ts';

/** The days that the menu shows for a period, with the real server and its time zone. `e2e` has the details. */
const base = 'http://localhost:9480';

/** The zone of the server, and its day there. */
async function dayOfServer(page: Page): Promise<{ zone: string; today: string }> {
  const answer = await page.evaluate(
    async (address) => (await fetch(address)).json(),
    `${base}/api/ui_settings/`,
  );
  const zone: string = answer.settings.time_zone;
  // Swedish writes a day as the API does.
  return { zone, today: new Intl.DateTimeFormat('sv-SE', { timeZone: zone }).format(new Date()) };
}

test('each period has exactly the documents of the days that the menu shows', async ({ page, request }) => {
  test.slow();
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const { zone, today } = await dayOfServer(page);
  const daysOf = (name: PeriodName) => daysFor('created', name, today, zone);
  // A document on each first and last day, and on the days right before and after them.
  const dates = new Set(
    periodNames.flatMap((name) => {
      const { from, to } = daysOf(name);
      return [from, to].flatMap((day) => [-1, 0, 1].map((days) => parseDate(day).add({ days }).toString()));
    }),
  );
  const created = new Map<number, string>();
  // The server reads several files at once.
  await Promise.all(
    [...dates].map(async (day) => {
      const id = await archive.import(`${day}-${mark}.txt`, `${mark} ${day}\n`, { created: day });
      created.set(id, day);
    }),
  );
  const list = async (query: Record<string, string>) => {
    const all = await archive.list('documents', String(new URLSearchParams({ ...query, page_size: '100' })));
    return all.map(({ id }: { id: number }) => created.get(id) ?? '').toSorted();
  };
  for (const name of periodNames) {
    const { from, to } = daysOf(name);
    const expected = [...dates].filter((day) => day >= from && day <= to).toSorted();
    expect(await list({ query: `created:${periods[name]}` }), name).toEqual(expected);
    expect(await list({ created__date__gte: from, created__date__lte: to }), name).toEqual(expected);
  }
  // Beside words, the period counts for all of them.
  const [first = '', second = ''] = [daysOf('today').from, daysOf('last-year').from];
  const words = `"${first}" OR "${second}"`;
  expect(await list({ query: words })).toEqual([first, second].toSorted());
  expect(await list({ query: `${words},created:"today"` })).toEqual([first]);
  expect(await list({ query: `created:"today",${words}` })).toEqual([first]);
  // While somebody is still typing a quote, the period counts too.
  expect(await list({ query: `created:"today","${second}` })).toEqual([]);
  expect(await list({ query: `created:"today","${first}` })).toEqual([first]);
  // The files came just now.
  expect(await list({ query: 'added:"today"' })).toHaveLength(dates.size);
  expect(await list({ query: `added:${periods['last-week']}` })).toHaveLength(dates.size);
  expect(await list({ query: 'added:"yesterday"' })).toEqual([]);

  // The same on the page. A period alone has the newest document first.
  await page.goto(`${base}/documents`);
  await page.getByRole('button', { name: /^Dates/ }).click();
  const part = page.getByRole('group', { name: 'Date', exact: true });
  await part.getByRole('button', { name: /Period$/ }).click();
  await page.getByRole('option', { name: 'Previous month' }).click();
  const { from, to } = daysOf('previous-month');
  const inWords = (day: string) =>
    new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeZone: 'UTC' }).format(new Date(day));
  await expect(part).toContainText(new RegExp(`${inWords(from)}\\W* to \\W*${inWords(to)}`));
  const expected = [...dates]
    .filter((day) => day >= from && day <= to)
    .toSorted()
    .reverse();
  const rows = page.locator('[data-document]');
  await expect(rows).toHaveCount(expected.length);
  const ids = await rows.evaluateAll((all) =>
    all.map((row) => Number((row as HTMLElement).dataset.document)),
  );
  expect(ids.map((id) => created.get(id))).toEqual(expected);
});

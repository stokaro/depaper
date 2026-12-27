import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive } from './archive.ts';

/** The dashboard with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const more = ['view_savedview', 'add_savedview', 'change_savedview'];
const block = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
/** The number behind a name in the last part of the page. */
const numberOf = (page: Page, name: string) =>
  block(page, 'The archive in numbers')
    .locator('dl > div')
    .filter({ has: page.locator('dt', { hasText: name }) })
    .locator('dd');
const rows = (page: Page, name: string) => block(page, name).locator('[data-document]');

test('the views of the user show their documents, and a new one appears without a reload', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const other = await Archive.open(await browser.newPage(), request, base, more);
  const own = randomBytes(4).toString('hex');
  const tag = await archive.createTag(`Bills ${own}`);
  const filter_rules = [{ rule_type: 6, value: String(tag) }];
  const bills = await archive.create('saved_views', { name: `Bills ${own}`, filter_rules, page_size: 2 });
  const all = await archive.create('saved_views', {
    name: `All ${own}`,
    filter_rules: [],
    sort_field: 'title',
    sort_reverse: false,
  });
  const documents: number[] = [];
  for (const name of ['a', 'b', 'c']) {
    const id = await archive.import(`${name}-${own}.txt`, `${name} ${own}\n`);
    await archive.change(id, { tags: [tag] });
    documents.push(id);
  }
  // Nobody else sees it, and nobody else counts it.
  await other.import(`hidden-${own}.txt`, `hidden ${own}\n`);
  await archive.savePreferences({ saved_views: { dashboard_views_visible_ids: [bills, all] } });

  await page.goto(`${base}/dashboard`);
  await expect(rows(page, `Bills ${own}`)).toHaveCount(2);
  await expect(block(page, `Bills ${own}`)).toContainText(/3\W* documents/);
  await expect(rows(page, `All ${own}`)).toHaveCount(3);
  const shown = await rows(page, `All ${own}`).evaluateAll((elements) =>
    elements.map((one) => Number(one.getAttribute('data-document'))),
  );
  expect(shown).toEqual(documents);

  // The numbers are those of this user, although the archive has more.
  await expect(numberOf(page, 'Documents')).toHaveText('3');
  await expect(numberOf(page, 'Tags')).toHaveText('1');
  const texts = await Promise.all(documents.map(async (id) => (await archive.read(id)).content));
  await expect(numberOf(page, 'Letters in all texts')).toHaveText(String([...texts.join('')].length));

  const late = await archive.import(`d-${own}.txt`, `d ${own}\n`);
  await expect(rows(page, `All ${own}`)).toHaveCount(4, { timeout: 15_000 });
  await expect(numberOf(page, 'Documents')).toHaveText('4', { timeout: 15_000 });
  await archive.change(late, { tags: [tag] });
  await expect(block(page, `Bills ${own}`)).toContainText(/4\W* documents/, { timeout: 15_000 });

  await rows(page, `All ${own}`)
    .nth(1)
    .getByRole('link', { name: `b-${own}`, exact: true })
    .click();
  await expect(page).toHaveURL(new RegExp(`/documents/${documents[1]}/details$`));
  await page.getByRole('button', { name: 'Next document' }).click();
  await expect(page).toHaveURL(new RegExp(`/documents/${documents[2]}/details$`));
});

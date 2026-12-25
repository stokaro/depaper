import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { Archive, button, title } from './archive.ts';

/** The trash and the newest version of a file, with the rules of the real server. */
const base = 'http://localhost:9480';
const mark = () => randomBytes(4).toString('hex');
const rows = (page: Page) => page.getByRole('row', { name: /^(?!Select)/ });
const row = (page: Page, name: string) => page.getByRole('row', { name, exact: true });
/** Rests on the sign of a row until the small window shows this text. */
async function look(page: Page, title: string, text: string) {
  const sign = page.getByRole('link', { name: new RegExp(`^Open the file of \\W*${title}`) });
  await sign.hover();
  await expect(page.getByRole('group', { name: 'Pages of the document' }).getByText(text)).toBeVisible();
  await page.keyboard.press('Escape');
}
const question = (page: Page) => page.getByRole('alertdialog', { name: 'Delete for good?' });
const confirm = (page: Page) => question(page).getByRole('button', { name: 'Delete for good' });

test('a document comes back with everything, and nobody else sees it in the trash', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, ['view_customfield', 'add_customfield']);
  const own = mark();
  const other = await browser.newPage();
  const reader = await Archive.open(other, request, base);
  const field = await archive.create('custom_fields', { name: `Number ${own}`, data_type: 'string' });
  const tag = await archive.createTag(`Tag ${own}`);
  const id = await archive.import('letter.txt', `Letter ${own}\n`, { title: `Letter ${own}` });
  await archive.change(id, {
    tags: [tag],
    custom_fields: [{ field, value: 'K-1' }],
    set_permissions: {
      view: { users: [reader.user.id], groups: [] },
      change: { users: [reader.user.id], groups: [] },
    },
  });
  const before = await archive.read(id);

  await page.goto(`${base}/documents/${id}/details`);
  await button(page, 'Delete this document').click();
  await page.getByRole('button', { name: 'Move to the trash' }).click();
  await expect(page.getByText(/^In the trash:/)).toBeVisible();
  await other.goto(`${base}/trash`);
  await expect(other.getByText('The trash is empty.')).toBeVisible();

  await page.goto(`${base}/trash`);
  await expect(row(page, `Letter ${own}`)).toContainText(/30\W* days left/);
  await look(page, `Letter ${own}`, `Letter ${own}`);
  await page.getByRole('button', { name: /^Restore \W*Letter/ }).click();
  await expect(page.getByText('The trash is empty.')).toBeVisible();
  await page.getByRole('link', { name: /^Open \W*Letter/ }).click();
  await expect(title(page)).toHaveValue(`Letter ${own}`);
  expect(await archive.read(id)).toEqual(before);
  await other.close();
});

test('exactly the documents of the question go for good', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const own = mark();
  const ids: number[] = [];
  for (const name of ['one', 'two', 'three'])
    ids.push(await archive.import(`${name}.txt`, `${name} ${own}\n`, { title: `${name} ${own}` }));
  const [one = 0, two = 0, three = 0] = ids;
  // The first one stays, and only its newer file goes.
  const version = await archive.addVersion(one, 'newer.txt', `newer ${own}\n`);
  await archive.remove(one, version);
  await archive.remove(two);
  await page.goto(`${base}/trash`);
  await expect(rows(page)).toHaveCount(2);
  await expect(page.getByRole('row', { name: `one ${own}` })).toContainText(/A version of this document/);
  await look(page, `one ${own}`, `newer ${own}`);
  await look(page, `two ${own}`, `two ${own}`);
  await button(page, 'Empty the trash').click();
  await expect(question(page)).toContainText(/2\W* documents disappear/);
  await expect(question(page)).toContainText(/1\W* of them is only a version/);
  await archive.remove(three);
  await confirm(page).click();
  await expect(page.getByText(/^\W*2\W* documents deleted for good$/).first()).toBeVisible();
  await expect(rows(page)).toHaveCount(1);
  await expect(row(page, `three ${own}`)).toBeVisible();
  await page.goto(`${base}/documents`);
  await expect(page.locator('[data-document]')).toHaveCount(1);
  await expect(page.getByText(`one ${own}`).first()).toBeVisible();
});

test('an open page shows the new file that another program sends', async ({ page, request }) => {
  test.slow();
  const archive = await Archive.open(page, request, base);
  const own = mark();
  const preview = page.getByRole('region', { name: 'Preview', exact: true });
  const id = await archive.import('draft.pdf', createPdf(`Draft ${own}`, 'Anna', 1), { title: 'Contract' });
  await page.goto(`${base}/documents/${id}/details`);
  await expect(preview.getByText(`Draft ${own}`)).toBeVisible();
  await archive.addVersion(id, 'final.txt', `The final text ${own}\n`);
  // The page asks every 30 seconds.
  await expect(preview.getByText(`The final text ${own}`)).toBeVisible({ timeout: 40_000 });
  await expect(preview.getByText(`Draft ${own}`)).toHaveCount(0);
  await archive.addVersion(id, 'signed.pdf', createPdf(`Signed ${own}`, 'Anna', 2));
  await title(page).fill('Signed contract');
  await button(page, 'Save').click();
  await expect(preview.getByText(`Signed ${own}`).first()).toBeVisible();
});

test('another title does not begin the file again while it loads', async ({ page, request }) => {
  test.slow();
  const archive = await Archive.open(page, request, base);
  const own = mark();
  const file = createPdf(`Report ${own}`, 'Anna', 60);
  const id = await archive.import('report.pdf', file, { title: 'Report' });
  const preview = page.getByRole('region', { name: 'Preview', exact: true });
  const asked: string[] = [];
  const tags = new Set<string | undefined>();
  let release = () => {};
  const saved = new Promise<void>((resolve) => {
    release = resolve;
  });
  // The server sends small parts. All behind the first one wait for the new title.
  await page.route('**/preview/*', async (route) => {
    const headers = route.request().headers();
    const [, first, last] = /^bytes=(\d+)-(\d*)$/.exec(headers.range ?? '') ?? [];
    const start = Number(first);
    asked.push(headers.range ?? '');
    if (start > 0) await saved;
    const answer = await route.fetch({
      headers: { ...headers, range: `bytes=${start}-${last || start + 9_999}` },
    });
    tags.add(answer.headers().etag);
    await route.fulfill({ response: answer });
  });
  await page.goto(`${base}/documents/${id}/preview`);
  await expect.poll(() => asked.length).toBeGreaterThan(1);
  await archive.change(id, { title: 'Report of the year' });
  release();
  const number = page.getByRole('textbox', { name: 'Page' });
  await expect(preview.getByText(/^of \W*60\W*$/)).toBeVisible();
  await number.fill('60');
  await number.press('Enter');
  await expect(
    page.getByRole('region', { name: /^Page \W*60\W*$/ }).getByText(`Report ${own}`, { exact: true }),
  ).toBeVisible();
  // The viewer still loads other parts of the file. They count too, and none of them may outlive the test.
  await page.unrouteAll({ behavior: 'wait' });
  expect(tags.size).toBe(2);
  expect(asked.filter((range) => range === 'bytes=0-')).toHaveLength(1);
});

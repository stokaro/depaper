import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { createPdf } from '../dev/pdf.ts';
import { Archive, button, cards, count } from './archive.ts';
import { headersOf } from './users.ts';

/** New files of selected documents, made by the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const joining = (page: Page) => page.getByRole('dialog', { name: /^Join/ });

/** Shows these documents and selects them, in this order. */
async function choose(page: Page, ids: readonly number[], action: RegExp): Promise<void> {
  await page.goto(`${base}/documents?id__in=${ids}`);
  await expect(cards(page)).toHaveCount(ids.length);
  for (const id of ids) await page.locator(`[data-document="${id}"]`).click({ position: { x: 3, y: 12 } });
  await button(page, 'Actions').click();
  await page.getByRole('menuitem', { name: action }).click();
}

/** Whether the picture of the first page is wider than high, once the browser has it. */
const isWide = (page: Page, id: number) =>
  page.locator(`[data-document="${id}"] img`).evaluate((image: HTMLImageElement) => {
    if (!image.naturalWidth) throw new Error('The picture is still on its way');
    return image.naturalWidth > image.naturalHeight;
  });

test('scans are turned, a text file is left out, and the selection stays', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const one = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const two = await archive.import(`two-${mark}.pdf`, createPdf(`Two ${mark}`, 'Anna', 2));
  const text = await archive.import(`list-${mark}.txt`, `Bread ${mark}\n`);
  await choose(page, [one, two, text], /^Turn/);
  await button(page, 'Turn right').click();
  await button(page, 'Turn').click();
  const done = notice(page, /pages of \W*2\W* documents are turned/);
  await done.getByText('Details').click();
  await expect(done).toContainText(new RegExp(`Left out, not a PDF file: \\W*list-${mark}`));
  for (const id of [one, two])
    await expect.poll(async () => (await archive.read(id)).versions.length, { timeout: 30_000 }).toBe(2);
  expect((await archive.read(text)).versions).toHaveLength(1);
  await expect(count(page)).toHaveText(/3.*selected$/);
  // The open list shows the turned pages without a reload.
  for (const id of [one, two])
    await expect.poll(() => isWide(page, id).catch(() => false), { timeout: 30_000 }).toBe(true);
  // The preview has the turned file too.
  await page.goto(`${base}/documents/${two}/details`);
  const sheet = page.locator('.page canvas').first();
  await expect(sheet).toBeVisible();
  const { width = 0, height = 0 } = (await sheet.boundingBox()) ?? {};
  expect(width).toBeGreaterThan(height);
});

test('two documents become one in the wanted order, and then the old ones go', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const bank = await archive.create('correspondents', { name: `Bank ${mark}` });
  const cover = await archive.import(`cover-${mark}.pdf`, createPdf(`Cover ${mark}`, 'Anna', 1));
  const contract = await archive.import(`contract-${mark}.pdf`, createPdf(`Contract ${mark}`, 'Anna', 2));
  await archive.change(cover, { correspondent: bank });
  const joined = async () =>
    (await archive.list('documents', 'page_size=50')).filter(
      ({ id }: { id: number }) => id !== cover && id !== contract,
    );

  await choose(page, [cover, contract], /^Join/);
  await joining(page)
    .getByRole('button', { name: new RegExp(`^Move \\W*contract-${mark}\\W* up$`) })
    .click();
  await joining(page)
    .getByRole('button', { name: /Take the fields from$/ })
    .click();
  await page.getByRole('option', { name: `cover-${mark}` }).click();
  await joining(page).getByRole('button', { name: 'Join', exact: true }).click();
  await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  await expect.poll(async () => (await joined()).length, { timeout: 30_000 }).toBe(1);
  const [first] = await joined();
  expect(first).toMatchObject({ page_count: 3, correspondent: bank });
  expect(first.content.indexOf(`Contract ${mark}`)).toBeLessThan(first.content.indexOf(`Cover ${mark}`));
  for (const id of [cover, contract]) expect((await archive.read(id)).deleted_at).toBeNull();

  // Once more, with the old documents to the trash.
  await choose(page, [cover, contract], /^Join/);
  await joining(page)
    .getByRole('checkbox', { name: /^Move the old documents to the trash/ })
    .press('Space');
  await joining(page).getByRole('button', { name: 'Join', exact: true }).click();
  await expect.poll(async () => (await joined()).length, { timeout: 30_000 }).toBe(2);
  await expect.poll(() => archive.list('documents', `id__in=${cover},${contract}`)).toEqual([]);
  await expect(cards(page)).toHaveCount(0);
});

test('who does not own a document joins it, but the old ones stay', async ({ page, request, browser }) => {
  const otherPage = await browser.newPage();
  const bert = await Archive.open(otherPage, request, base);
  await otherPage.close();
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const one = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const two = await archive.import(`two-${mark}.pdf`, createPdf(`Two ${mark}`, 'Anna', 1));
  const own = { users: [archive.user.id], groups: [] };
  await archive.change(two, { owner: bert.user.id, set_permissions: { view: own, change: own } });
  await choose(page, [one, two], /^Join/);
  const removal = joining(page).getByRole('checkbox', { name: /^Move the old documents to the trash/ });
  await expect(removal).toHaveAttribute('aria-readonly', 'true');
  // Another program can ask for it, and the server refuses.
  const answer = await request.post(`${base}/api/documents/merge/`, {
    headers: headersOf(archive.user),
    data: { documents: [one, two], delete_originals: true },
  });
  expect(answer.status()).toBe(403);
  await joining(page).getByRole('button', { name: 'Join', exact: true }).click();
  await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  await expect
    .poll(async () => (await archive.list('documents', 'page_size=50')).length, { timeout: 30_000 })
    .toBe(3);
});

test('a document that is deleted while the dialog is open does not stop the others', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const mark = randomBytes(4).toString('hex');
  const one = await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1));
  const two = await archive.import(`two-${mark}.pdf`, createPdf(`Two ${mark}`, 'Anna', 1));
  await choose(page, [one, two], /^Turn/);
  await button(page, 'Turn right').click();
  await archive.remove(two);
  await button(page, 'Turn').click();
  await expect(page.getByRole('dialog')).toContainText(
    new RegExp(`Deleted or hidden from you: \\W*two-${mark}`),
  );
  await button(page, 'Turn').click();
  await expect(notice(page, /pages of \W*1\W* document are turned/)).toBeVisible();
  await expect.poll(async () => (await archive.read(one)).versions.length, { timeout: 30_000 }).toBe(2);
});

test.describe('a file with a password', () => {
  const importThree = async (archive: Archive, mark: string) => [
    await archive.import(`one-${mark}.pdf`, createPdf(`One ${mark}`, 'Anna', 1)),
    await archive.import(`two-${mark}.pdf`, createPdf(`Two ${mark}`, 'Anna', 1)),
    await archive.import(`locked-${mark}.pdf`, createPdf(`Locked ${mark}`, 'Anna', 1, { phrase: mark })),
  ];
  const merged = async (archive: Archive, ids: readonly number[]) =>
    (await archive.list('documents', 'page_size=50')).filter(({ id }: { id: number }) => !ids.includes(id));

  test('is not turned, and the notice names it', async ({ page, request }) => {
    const archive = await Archive.open(page, request, base);
    const mark = randomBytes(4).toString('hex');
    const ids = await importThree(archive, mark);
    await choose(page, ids, /^Turn/);
    await button(page, 'Turn right').click();
    await button(page, 'Turn').click();
    // The page finds the document in the sentence of the server. If the sentence changes, this test fails.
    const partly = notice(
      page,
      new RegExp(`^Not all documents were turned.*could not turn: \\W*locked-${mark}`),
    );
    await partly.getByText('Details').click();
    await expect(partly).toContainText(new RegExp(`Left out, protected with a password: \\W*locked-${mark}`));
    for (const [id, versions] of [
      [ids[0], 2],
      [ids[2], 1],
    ] as const)
      await expect
        .poll(async () => (await archive.read(id as number)).versions.length, { timeout: 30_000 })
        .toBe(versions);
  });

  test('is never counted for a user who may not see tasks', async ({ page, request }) => {
    const archive = await Archive.open(page, request, base, [], ['view_paperlesstask']);
    const ids = await importThree(archive, randomBytes(4).toString('hex'));
    await choose(page, ids, /^Join/);
    await joining(page).getByRole('button', { name: 'Join', exact: true }).click();
    const end = notice(page, /has the pages of|The server has finished joining/);
    await expect(end).toHaveText(/^The server has finished joining\. .*before you delete the old ones/);
    await expect.poll(async () => (await merged(archive, ids)).length, { timeout: 30_000 }).toBe(1);
    const [joined] = await merged(archive, ids);
    expect(joined.page_count).toBe(2);
  });
});

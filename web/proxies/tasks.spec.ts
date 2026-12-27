import { randomBytes } from 'node:crypto';
import { type APIRequestContext, expect, type Page, test } from '@playwright/test';
import { Archive, button } from './archive.ts';
import { headersOf } from './users.ts';

/** The page of the background tasks, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const damaged = '%PDF-1.7\nThis is no document.\n%%EOF\n';
const entry = (page: Page, name: string) => page.locator('[data-task]').filter({ hasText: name });

/** Sends a file, and waits for the end of its task, also without success. Returns the number of the task. */
async function send(request: APIRequestContext, archive: Archive, name: string, content: string) {
  const headers = headersOf(archive.user);
  const mimeType = name.endsWith('.pdf') ? 'application/pdf' : 'text/plain';
  const document = { name, mimeType, buffer: Buffer.from(content) };
  const answer = await request.post(`${base}/api/documents/post_document/`, {
    headers,
    multipart: { document },
  });
  expect(answer.status()).toBe(200);
  const task: string = await answer.json();
  await expect
    .poll(async () => (await archive.list('tasks', `task_id=${task}`))[0]?.status, { timeout: 60_000 })
    .toMatch(/success|failure/);
  return task;
}

test('a new file, a damaged one and a copy: each says what came out, and opening the first dismisses it', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, ['change_paperlesstask']);
  const own = randomBytes(4).toString('hex');
  const task = await send(request, archive, `new-${own}.txt`, `A letter ${own}\n`);
  await send(request, archive, `damaged-${own}.pdf`, damaged);
  await send(request, archive, `copy-${own}.txt`, `A letter ${own}\n`);
  await page.goto(`${base}/tasks?text=${own}`);
  await expect(page.locator('[data-task]')).toHaveCount(3);
  await expect(page.getByRole('region', { name: 'Needs attention', exact: true })).toContainText(
    `damaged-${own}.pdf`,
  );
  await expect(entry(page, `damaged-${own}`)).toContainText(/Failed.*damaged-.*Depaper keeps the file as/);
  const copy = entry(page, `copy-${own}`);
  await expect(copy).toContainText('File was there already');
  await expect(entry(page, `new-${own}`)).not.toContainText('File was there already');
  const older = copy.getByRole('link', { name: 'Open the document that was there before' });
  const link = entry(page, `new-${own}`).getByRole('link', { name: 'Open the document' });
  await expect(older).toHaveAttribute('href', (await link.getAttribute('href')) ?? '');

  await link.click();
  await expect(page.getByRole('heading', { level: 1, name: `new-${own}` })).toBeVisible();
  await expect.poll(async () => (await archive.list('tasks', `task_id=${task}`))[0]?.acknowledged).toBe(true);
  await page.goto(`${base}/tasks?text=${own}`);
  await expect(page.locator('[data-task]')).toHaveCount(2);
  // The number of the task still finds it.
  await page.goto(`${base}/tasks?task_id=${task}`);
  await expect(entry(page, `new-${own}`)).toContainText('Dismissed');
});

test('"Dismiss all" leaves what the filter does not find, and what ends while the question is open', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, ['change_paperlesstask']);
  const own = randomBytes(4).toString('hex');
  for (const name of [`a-${own}.txt`, `b-${own}.txt`, 'other.txt'])
    await send(request, archive, name, `${name} ${own}\n`);
  await send(request, archive, `c-${own}.pdf`, damaged);
  await page.goto(`${base}/tasks?text=${own}`);
  await button(page, /^Dismiss all \W*3/).click();
  const question = page.getByRole('alertdialog', { name: 'Dismiss these entries?' });
  await expect(question).toContainText(/3\W* entries disappear.*1\W* of them has failed/);
  await send(request, archive, `late-${own}.pdf`, `${damaged}${own}`);
  await button(question, 'Dismiss').click();
  await expect(page.locator('[data-task]')).toHaveCount(1);
  await expect(entry(page, `late-${own}.pdf`)).toContainText('Failed');
  const left = await archive.list('tasks', 'acknowledged=false&page_size=100');
  const names = left.map((task: { input_data: { filename?: string } }) => task.input_data.filename);
  expect(names).toEqual(expect.arrayContaining([`late-${own}.pdf`, 'other.txt']));
  expect(names).not.toContain(`c-${own}.pdf`);
});

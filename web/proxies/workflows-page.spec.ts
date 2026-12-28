import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive, button } from './archive.ts';

/** The page for workflows with the real server, which then runs one. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const dialog = (page: Page) => page.getByRole('dialog', { name: /workflow$/ });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });

test('a workflow from the page changes the next document', async ({ page, request }) => {
  test.setTimeout(120_000);
  const rights = ['view', 'add', 'change', 'delete'].map((action) => `${action}_workflow`);
  const archive = await Archive.open(page, request, base, rights);
  const own = randomBytes(4).toString('hex');
  const tag = await archive.create('tags', { name: `Water ${own}` });
  await page.goto(`${base}/workflows`);
  await button(page, 'New workflow').click();
  await dialog(page).getByRole('textbox', { name: 'Name', exact: true }).fill(`Bills ${own}`);
  await button(dialog(page), 'Add a trigger').click();
  await dialog(page)
    .getByRole('button', { name: /^Import started/ })
    .click();
  await page.getByRole('option', { name: 'Document added' }).click();
  // Without a filter, it would also change the documents of the other tests.
  await dialog(page).getByRole('textbox', { name: 'Name of the file' }).fill(`${own}*`);
  await button(dialog(page), 'Add an action').click();
  await dialog(page).getByRole('combobox', { name: 'Tags', exact: true }).fill(own);
  await page.getByRole('option', { name: `Water ${own}` }).click();
  await page.keyboard.press('Escape');
  // A mistake in a title comes back to its action.
  const title = dialog(page).getByRole('textbox', { name: 'Title', exact: true });
  await title.fill('{{ nothing_of_this_name }}');
  await button(dialog(page), 'Create').click();
  await expect(title).toHaveAttribute('aria-invalid', 'true');
  await title.fill(`Bill ${own} of {{ created_year }}`);
  await button(dialog(page), 'Create').click();
  await expect(row(page, `Bills ${own}`)).toContainText('Document added');
  await expect(row(page, `Bills ${own}`)).not.toContainText('does not have this yet');

  const id = await archive.import(`${own}.txt`, `Water bill ${own}\n`, { created: '2024-05-05' });
  expect(await archive.read(id)).toMatchObject({ title: `Bill ${own} of 2024`, tags: [tag] });

  // After the switch, the next one stays as it is.
  await page.getByRole('checkbox', { name: new RegExp(`Bills ${own}\\W* is on$`) }).press('Space');
  await expect(row(page, `Bills ${own}`)).toContainText('Off');
  const isOn = async () =>
    (await archive.list('workflows', '')).find(({ name }: { name: string }) => name === `Bills ${own}`)
      ?.enabled;
  await expect.poll(isOn).toBe(false);
  const other = await archive.import(`${own}-2.txt`, `Water bill 2 ${own}\n`, {});
  expect((await archive.read(other)).tags).toEqual([]);

  await page.getByRole('button', { name: new RegExp(`^Delete \\W*Bills ${own}`) }).click();
  await button(page.getByRole('alertdialog'), 'Delete').click();
  await expect(row(page, `Bills ${own}`)).toHaveCount(0);
});

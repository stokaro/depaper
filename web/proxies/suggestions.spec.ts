import { randomBytes } from 'node:crypto';
import { expect, test } from '@playwright/test';
import { Archive } from './archive.ts';

/** What the real server suggests goes into the fields of a document. */
const base = 'http://localhost:9480';

test('a rule and a date of the text become suggestions, and are saved after a click', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const own = randomBytes(4).toString('hex');
  const text = `Water bill ${own}\nMusterstadt, 9 March 2024\nPay until 1 April 2024\n`;
  const id = await archive.import(`${own}.txt`, text, { title: `Water ${own}`, created: '2024-05-05' });
  // The rule is newer than the document, so nothing was assigned with the import.
  const sender = await archive.create('correspondents', {
    name: `Waterworks ${own}`,
    match: own,
    matching_algorithm: 1,
  });
  await page.goto(`${base}/documents/${id}/details`);
  await page.getByRole('button', { name: 'Look for suggestions' }).click();
  const offer = (field: string) => page.locator(`[data-field="${field}"]`).getByRole('toolbar');
  await expect(offer('created').getByRole('button')).toHaveText([/Mar 9, 2024/, /Apr 1, 2024/]);
  await offer('correspondent')
    .getByRole('button', { name: `Waterworks ${own}` })
    .click();
  await offer('created')
    .getByRole('button', { name: /Mar 9, 2024/ })
    .click();
  await expect(page.getByRole('combobox', { name: 'Correspondent' })).toHaveValue(`Waterworks ${own}`);
  expect((await archive.read(id)).correspondent).toBeNull();
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  expect(await archive.read(id)).toMatchObject({ correspondent: sender, created: '2024-03-09' });
});

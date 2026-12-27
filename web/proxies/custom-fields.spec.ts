import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { Archive, button } from './archive.ts';

/** The page with the custom fields, with the real server. The tests of `e2e` have the details. */
const base = 'http://localhost:9480';
const more = ['view', 'add', 'change', 'delete'].map((action) => `${action}_customfield`);
const dialog = (page: Page) => page.getByRole('dialog', { name: /custom field$/ });
const choice = (page: Page, number: number) =>
  dialog(page).getByRole('textbox', { name: new RegExp(`^Choice \\W*${number}\\W*$`) });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^${name}`) });
const saved = (page: Page, name: string) =>
  expect(page.getByRole('alertdialog').filter({ hasText: new RegExp(`^Saved: \\W*${name}`) })).toBeVisible();

interface Choice {
  id: string;
  label: string;
}

test('choices are typed, renamed, sorted and removed, and only a removed one takes its value along', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const name = `State ${randomBytes(4).toString('hex')}`;
  await page.goto(`${base}/attributes/customfields`);
  await button(page, 'New custom field').click();
  await dialog(page).getByRole('textbox', { name: 'Name', exact: true }).fill(name);
  await dialog(page).getByRole('button', { name: /Type$/ }).click();
  await page.getByRole('option', { name: 'Choice', exact: true }).click();
  await choice(page, 1).fill('Open');
  for (const label of ['Paid', 'Late']) {
    await page.keyboard.press('Enter');
    await page.keyboard.type(label);
  }
  await button(page, 'Create').click();
  await expect(row(page, name)).toBeVisible();
  const field = async () =>
    (await archive.list('custom_fields', `name__iexact=${encodeURIComponent(name)}`))[0] as {
      id: number;
      extra_data: { select_options: Choice[] };
    };
  const { id, extra_data } = await field();
  const [open, paid, late] = extra_data.select_options;
  expect([open?.label, paid?.label, late?.label]).toEqual(['Open', 'Paid', 'Late']);
  const documents = [
    await archive.import(`one-${name}.txt`, `one ${name}\n`),
    await archive.import(`two-${name}.txt`, `two ${name}\n`),
  ];
  const [one = 0, two = 0] = documents;
  await archive.change(one, { custom_fields: [{ field: id, value: open?.id }] });
  await archive.change(two, { custom_fields: [{ field: id, value: late?.id }] });

  await page.reload();
  await expect(row(page, name)).toContainText(/2/);
  await row(page, name).getByRole('button', { name: /^Edit/ }).click();
  await choice(page, 1).fill('Not paid');
  await dialog(page)
    .getByRole('button', { name: /^Move \W*Paid\W* up/ })
    .click();
  await dialog(page)
    .getByRole('button', { name: /^Remove the choice \W*Late/ })
    .click();
  await button(page, 'Remove the choice').click();
  await button(page, 'Save').click();
  await saved(page, name);
  expect((await field()).extra_data.select_options).toEqual([
    { id: paid?.id, label: 'Paid' },
    { id: open?.id, label: 'Not paid' },
  ]);
  expect((await archive.read(one)).custom_fields).toEqual([{ field: id, value: open?.id }]);
  await expect
    .poll(async () => (await archive.read(two)).custom_fields)
    .toEqual([{ field: id, value: null }]);
  await page.goto(`${base}/documents/${one}/details`);
  await expect(page.getByRole('combobox', { name })).toHaveValue('Not paid');
});

test('a choice that somebody adds right before the save stays, and so does its value', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const name = `State ${randomBytes(4).toString('hex')}`;
  const options = (...choices: Choice[]) => ({ extra_data: { select_options: choices } });
  const [open, paid, late] = ['Open', 'Paid', 'Late'].map((label) => ({ id: label.toLowerCase(), label }));
  if (!open || !paid || !late) throw new Error('There are three');
  const id = await archive.create('custom_fields', { name, data_type: 'select', ...options(open, paid) });
  const document = await archive.import(`one-${name}.txt`, `one ${name}\n`);
  await page.goto(`${base}/attributes/customfields`);
  await row(page, name).getByRole('button', { name: /^Edit/ }).click();
  await dialog(page)
    .getByRole('button', { name: /^Remove the choice \W*Paid/ })
    .click();
  await button(page, 'Remove the choice').click();
  const answers: number[] = [];
  await page.route(`**/api/custom_fields/${id}/`, async (route) => {
    if (route.request().method() !== 'PATCH') return route.continue();
    if (!answers.length) {
      await archive.change(id, options(open, paid, late), 'custom_fields');
      await archive.change(document, { custom_fields: [{ field: id, value: 'late' }] });
    }
    const answer = await route.fetch();
    answers.push(answer.status());
    await route.fulfill({ response: answer });
  });
  await button(page, 'Save').click();
  await saved(page, name);
  expect(answers).toEqual([409, 200]);
  const [field] = await archive.list('custom_fields', `id=${id}`);
  expect(field.extra_data.select_options).toEqual([open, late]);
  expect((await archive.read(document)).custom_fields).toEqual([{ field: id, value: 'late' }]);
});

test('the number of a field leads to its documents, and the question for a choice counts what the user sees', async ({
  page,
  request,
  browser,
}) => {
  const archive = await Archive.open(page, request, base, more);
  const name = `State ${randomBytes(4).toString('hex')}`;
  const select_options = [
    { id: 'open', label: 'Open' },
    { id: 'paid', label: 'Paid' },
  ];
  const id = await archive.create('custom_fields', {
    name,
    data_type: 'select',
    extra_data: { select_options },
  });
  const other = await Archive.open(await browser.newPage(), request, base, more);
  const give = async (owner: Archive, file: string, value: string | null) => {
    const document = await owner.import(`${file}-${name}.txt`, `${file} ${name}\n`);
    await owner.change(document, { custom_fields: [{ field: id, value }] });
    return document;
  };
  const own = [await give(archive, 'one', 'open'), await give(archive, 'two', null)];
  await archive.import(`none-${name}.txt`, `none ${name}\n`);
  // The user of this page cannot see these two.
  for (const file of ['three', 'four']) await give(other, file, 'open');

  await page.goto(`${base}/attributes/customfields`);
  await row(page, name)
    .getByRole('link', { name: /2\W* documents with/ })
    .click();
  const shown = page.locator('[data-document]');
  await expect(shown).toHaveCount(2);
  const ids = await shown.evaluateAll((all) => all.map((one) => Number(one.getAttribute('data-document'))));
  expect(ids.toSorted()).toEqual(own.toSorted());
  await page.goBack();
  await row(page, name).getByRole('button', { name: /^Edit/ }).click();
  await dialog(page)
    .getByRole('button', { name: /^Remove the choice \W*Open/ })
    .click();
  await expect(dialog(page).getByRole('group', { name: 'Remove this choice?' })).toContainText(
    /At least \W*1\W* document has the choice “\W*Open/,
  );
  await button(page, 'Keep it').click();
});

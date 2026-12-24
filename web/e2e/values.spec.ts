import type { APIRequestContext, Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, comeBack, expect, ownDocument, requestsOf, sentChanges, test } from './test.ts';
import { allValues, showCustom } from './views.ts';

type Document = components['schemas']['Document'];

const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const save = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });
const saved = (page: Page) => page.getByText('Saved.', { exact: true });
const section = (page: Page) => page.getByRole('region', { name: 'Custom fields' });
const field = (page: Page, name: string) => section(page).getByRole('textbox', { name, exact: true });
const removeField = (page: Page, name: string) =>
  page.getByRole('button', { name: new RegExp(`^Remove the field \\W*${name}\\W*$`) });
/** The chosen entries below a field. */
const chosen = (page: Page, name: string) => page.getByRole('grid', { name, exact: true }).getByRole('row');
const search = (page: Page) => page.getByRole('searchbox', { name: /^Search in/ });

const change = async (request: APIRequestContext, id: number, data: Partial<Document>) =>
  expect((await request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
const stored = async (request: APIRequestContext, id: number): Promise<Document> =>
  (await request.get(`api/documents/${id}/`)).json();
const valuesOf = async (request: APIRequestContext, id: number) =>
  Object.fromEntries((await stored(request, id)).custom_fields.map(({ field, value }) => [field, value]));

async function open(page: Page, id: number): Promise<unknown[]> {
  const changes = sentChanges(page);
  await page.goto(`documents/${id}/details`);
  await expect(title(page)).toBeVisible();
  return changes;
}

async function saves(page: Page): Promise<void> {
  await save(page).click();
  await expect(saved(page)).toBeVisible();
}

/** Opens the list of the other fields, takes these ones by their names, and closes it. */
async function add(page: Page, ...names: string[]): Promise<void> {
  await page.getByRole('button', { name: 'Add a field' }).click();
  for (const name of names) {
    await search(page).fill(name);
    await expect(page.getByRole('option')).toHaveCount(1);
    await search(page).press('Enter');
    await expect(search(page)).toHaveValue('');
  }
  await page.keyboard.press('Escape');
  await expect(search(page)).toHaveCount(0);
}

test.describe('custom fields', () => {
  test('of each type are added, filled, saved, and the same after loading again', async ({
    page,
    request,
  }) => {
    const id = ownDocument(202);
    const changes = await open(page, id);
    const names = ['Contract number', 'Remarks', 'Website', 'Valid until', 'Checked', 'Meter reading'];
    await add(page, ...names, 'Floor area', 'Amount', 'Belongs to', 'Payment');
    // The newest field has the focus.
    await expect(page.getByRole('combobox', { name: 'Payment' })).toBeFocused();
    await page.keyboard.type('paid');
    await page.keyboard.press('Enter');
    await field(page, 'Contract number').fill('K-1');
    await field(page, 'Remarks').fill('The first line\nand the second one');
    await field(page, 'Website').fill('https://example.test/contract');
    await field(page, 'Valid until').fill('12/31/9999');
    await page.getByRole('checkbox', { name: 'Checked' }).press('Space');
    await field(page, 'Meter reading').fill('48211');
    await field(page, 'Floor area').fill('12.75');
    await field(page, 'Amount').fill('99.9');
    const links = page.getByRole('combobox', { name: 'Belongs to' });
    const target = await stored(request, 3);
    await links.fill(target.title);
    await page.getByRole('option', { name: target.title, exact: true }).first().click();
    await page.keyboard.press('Escape');
    await saves(page);
    expect(changes).toHaveLength(1);

    const expected = Object.fromEntries(allValues.map((one) => [one.field, one.value]));
    const { 9: linked, ...values } = await valuesOf(request, id);
    expect(values).toEqual({
      ...values,
      ...Object.fromEntries(Object.entries(expected).filter(([key]) => key !== '9')),
    });
    expect(linked).toHaveLength(1);

    await page.reload();
    await expect(field(page, 'Contract number')).toHaveValue('K-1');
    await expect(field(page, 'Remarks')).toHaveValue('The first line\nand the second one');
    await expect(field(page, 'Website')).toHaveValue('https://example.test/contract');
    await expect(field(page, 'Valid until')).toHaveValue('12/31/9999');
    await expect(page.getByRole('checkbox', { name: 'Checked' })).toBeChecked();
    await expect(field(page, 'Meter reading')).toHaveValue('48211');
    await expect(field(page, 'Floor area')).toHaveValue('12.75');
    await expect(field(page, 'Amount')).toHaveValue('99.90');
    await expect(section(page).getByRole('textbox', { name: /^Currency:/ })).toHaveValue('EUR');
    await expect(chosen(page, 'Belongs to')).toHaveText([target.title]);
    await expect(page.getByRole('combobox', { name: 'Payment' })).toHaveValue('Paid');
    await expect(save(page)).toBeDisabled();
  });

  test('stay in sight when a box far below gets the focus', async ({ page, request }) => {
    const id = ownDocument(238);
    await change(request, id, { custom_fields: allValues });
    await page.setViewportSize({ width: 1280, height: 600 });
    await open(page, id);
    await page.getByRole('checkbox', { name: 'Checked' }).focus();
    await expect(section(page).getByText('Checked', { exact: true })).toBeInViewport();
    expect(await page.getByRole('main').evaluate((main) => main.scrollTop)).toBe(0);
  });

  test('that are emptied have no value, and stay on the document', async ({ page, request }) => {
    const id = ownDocument(203);
    await change(request, id, { custom_fields: allValues });
    await open(page, id);
    for (const name of [
      'Contract number',
      'Remarks',
      'Website',
      'Valid until',
      'Meter reading',
      'Floor area',
      'Amount',
    ])
      await field(page, name).fill('');
    const empty = (name: string) =>
      section(page).getByRole('button', { name: new RegExp(`^Empty the field: \\W*${name}`) });
    await empty('Checked').click();
    await empty('Payment').click();
    const links = chosen(page, 'Belongs to');
    await expect(links).toHaveCount(2);
    await links.first().getByRole('button', { name: 'Remove' }).click();
    await expect(links).toHaveCount(1);
    await links.first().getByRole('button', { name: 'Remove' }).click();
    await expect(section(page).getByText('No linked documents')).toBeVisible();
    await saves(page);
    const values = allValues.map(({ field }) => [field, null]);
    expect(await valuesOf(request, id)).toEqual(Object.fromEntries(values));
    await page.reload();
    await expect(field(page, 'Contract number')).toHaveValue('');
    await expect(removeField(page, 'Contract number')).toBeVisible();
  });

  test('take numbers and dates as the language of the user writes them', async ({ page, request }) => {
    const id = ownDocument(204);
    await asUser(page, { settings: { language: 'de-de' } });
    await change(request, id, { custom_fields: [4, 6, 7, 8].map((one) => ({ field: one, value: null })) });
    await page.goto(`documents/${id}/details`);
    const german = (name: string) =>
      page.getByRole('region', { name: 'Eigene Felder' }).getByRole('textbox', { name, exact: true });
    await german('Amount').fill('99,9');
    await german('Floor area').fill('1.234,5');
    await german('Meter reading').fill('48.211');
    await german('Valid until').fill('31.12.9999');
    await page.getByRole('button', { name: 'Speichern', exact: true }).click();
    await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
    const expected = { 4: '9999-12-31', 6: 48_211, 7: 1234.5, 8: 'EUR99.90' };
    expect(await valuesOf(request, id)).toEqual(expected);
    await expect(german('Amount')).toHaveValue('99,90');
  });

  test('with an entry that is not clear stop the save, and say why at the field', async ({
    page,
    request,
  }) => {
    const id = ownDocument(205);
    await change(request, id, { custom_fields: allValues });
    const changes = await open(page, id);
    for (const [name, typed, reason, right] of [
      ['Meter reading', '12.5', 'Type a whole number.', '12'],
      ['Meter reading', '3000000000', /Type a number from \W*-2147483648/, '12'],
      ['Floor area', '1,23', /This number is not clear/, '1.23'],
      ['Amount', '1.234', 'An amount has at most two decimals.', '1234'],
      ['Valid until', '02/31/2026', /This month has no day/, '02/28/2026'],
    ] as const) {
      await field(page, name).fill(typed);
      await title(page).click();
      await expect(field(page, name)).toHaveAttribute('aria-invalid', 'true');
      await expect(field(page, name)).toHaveAccessibleDescription(reason);
      await save(page).click();
      await expect(page.getByRole('alert').filter({ hasText: name })).toBeVisible();
      await expect(field(page, name)).toBeFocused();
      await expect(field(page, name)).toHaveValue(typed);
      await field(page, name).fill(right);
    }
    const currency = section(page).getByRole('textbox', { name: /^Currency:/ });
    await currency.fill('eu');
    await save(page).click();
    await expect(field(page, 'Amount')).toHaveAccessibleDescription(/three letters/);
    await currency.fill('chf');
    expect(changes).toEqual([]);
    await saves(page);
    expect(await valuesOf(request, id)).toMatchObject({ 4: '2026-02-28', 6: 12, 7: 1.23, 8: 'CHF1234.00' });
  });

  test('that the server refuses have its reason at the field', async ({ page, request }) => {
    const id = ownDocument(206);
    await change(request, id, {
      custom_fields: [
        { field: 6, value: 1 },
        { field: 1, value: 'K-1' },
      ],
    });
    await open(page, id);
    await field(page, 'Contract number').fill('K'.repeat(129));
    await save(page).click();
    await expect(field(page, 'Contract number')).toHaveAccessibleDescription(/at most 128 characters/);
    await expect(page.getByRole('alert').filter({ hasText: 'Contract number' })).toBeVisible();
    await field(page, 'Contract number').fill('K-2');
    await saves(page);
  });

  test('are added and removed with the keyboard only, and the focus is never lost', async ({
    page,
    request,
    browserName,
  }) => {
    const id = ownDocument(207);
    await change(request, id, {
      custom_fields: [
        { field: 1, value: 'K-1' },
        { field: 6, value: 5 },
      ],
    });
    await open(page, id);
    const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
    await field(page, 'Meter reading').focus();
    await page.keyboard.press(tab);
    await expect(removeField(page, 'Meter reading')).toBeFocused();
    await page.keyboard.press(tab);
    await expect(page.getByRole('button', { name: 'Add a field' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(search(page)).toBeFocused();
    await page.keyboard.type('remar');
    await page.keyboard.press('Enter');
    // The list stays open, and the arrows also find a field.
    await expect(search(page)).toBeFocused();
    await expect(page.getByRole('option', { name: 'Remarks' })).toHaveCount(0);
    await page.keyboard.press('ArrowDown');
    await expect(page.getByRole('option', { name: 'Amount' })).toHaveAttribute('data-focused', 'true');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    await expect(field(page, 'Amount')).toBeFocused();
    await page.keyboard.type('5');

    await removeField(page, 'Contract number').focus();
    await page.keyboard.press('Enter');
    await expect(field(page, 'Contract number')).toHaveCount(0);
    await expect(removeField(page, 'Meter reading')).toBeFocused();
    await removeField(page, 'Amount').press('Enter');
    await expect(removeField(page, 'Remarks')).toBeFocused();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('button', { name: 'Add a field' })).toBeFocused();
    await save(page).press('Enter');
    await expect(saved(page)).toBeVisible();
    expect((await stored(request, id)).custom_fields).toEqual([]);
  });

  test('that are new are created from the list of fields', async ({ page }) => {
    const id = ownDocument(208);
    await open(page, id);
    const name = `Room ${Math.random()}`;
    await page.getByRole('button', { name: 'Add a field' }).click();
    await search(page).fill(name);
    await page.getByRole('button', { name: /^Create/ }).click();
    const dialog = page.getByRole('dialog', { name: 'New custom field' });
    await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue(name);
    await dialog.getByRole('button', { name: /Type$/ }).click();
    await page.getByRole('option', { name: 'Choice' }).click();
    await expect(dialog.getByRole('button', { name: 'Create' })).toBeDisabled();
    await dialog.getByRole('textbox', { name: 'Choices' }).fill('Cellar\nAttic\n\nAttic');
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(dialog).toHaveCount(0);
    const choice = page.getByRole('combobox', { name });
    await expect(choice).toBeFocused();
    await page.keyboard.type('attic');
    await page.keyboard.press('Enter');
    await saves(page);
    await page.reload();
    await expect(choice).toHaveValue('Attic');
    // Another field cannot have this name.
    await page.getByRole('button', { name: 'Add a field' }).click();
    await page.getByRole('button', { name: 'New custom field' }).click();
    await dialog.getByRole('textbox', { name: 'Name' }).fill(name);
    await page.keyboard.press('Enter');
    await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveAccessibleDescription(/already/);
  });

  test('keep a choice that does not exist anymore', async ({ page, request }) => {
    const id = ownDocument(209);
    await change(request, id, { custom_fields: [{ field: 10, value: 'gone' }] });
    await open(page, id);
    await expect(page.getByText('The present choice does not exist anymore.')).toBeVisible();
    await title(page).fill('Another title');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 10: 'gone' });
  });

  test('stay when the user may not see any custom field', async ({ page, request }) => {
    const id = ownDocument(210);
    await change(request, id, { custom_fields: allValues.slice(0, 2) });
    await asUser(page, { permissions: ['view_uisettings', 'view_document', 'change_document'] });
    const changes = await open(page, id);
    await expect(page.getByText(/has \W*2\W* custom fields that you may not see/)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Add a field' })).toHaveCount(0);
    await title(page).fill('Another title');
    await saves(page);
    expect(changes).toEqual([{ title: 'Another title' }]);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-1', 2: allValues[1]?.value });
  });

  test('open only addresses that are safe', async ({ page, request }) => {
    const id = ownDocument(211);
    const link = (within: Locator, address: string) => within.locator(`a[href^="${address}"]`);
    for (const [value, isSafe] of [
      ['javascript:alert(1)', false],
      ['file:///x', false],
      ['mailto:a@example.test', true],
      ['https://example.test/', true],
    ] as const) {
      await change(request, id, { custom_fields: [{ field: 3, value }] });
      await page.goto(`documents/${id}/details`);
      await expect(field(page, 'Website')).toHaveValue(value);
      await expect(page.getByRole('link', { name: /^Open in a new tab/ })).toHaveCount(isSafe ? 1 : 0);
      await expect(link(page.locator('body'), value)).toHaveCount(isSafe ? 1 : 0);
      for (const form of ['table', 'smallCards'] as const) {
        const list = await page.context().newPage();
        await showCustom(list, form);
        await list.goto(`documents?id__in=${id}`);
        const row = list.locator('[data-document]');
        await expect(row.getByText(value)).toBeVisible();
        await expect(link(row, value)).toHaveCount(isSafe ? 1 : 0);
        await list.close();
      }
    }
  });
});

test.describe('a save', () => {
  test('that takes its time keeps the field that was added meanwhile', async ({ page, request }) => {
    const id = ownDocument(212);
    const changes = await open(page, id);
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() === 'PATCH') await new Promise((resolve) => setTimeout(resolve, 3000));
      await route.fallback();
    });
    await title(page).fill('Saved slowly');
    await save(page).click();
    await add(page, 'Contract number');
    await field(page, 'Contract number').fill('K-9');
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Saved slowly');
    await expect(field(page, 'Contract number')).toHaveValue('K-9');
    await expect(save(page)).toBeEnabled();
    await saves(page);
    expect(changes).toEqual([{ title: 'Saved slowly' }, { custom_fields: [{ field: 1, value: 'K-9' }] }]);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-9' });
  });

  test('keeps the custom fields and the tags of somebody else', async ({ page, request }) => {
    const id = ownDocument(213);
    await change(request, id, {
      tags: [4],
      custom_fields: [
        { field: 1, value: 'K-1' },
        { field: 6, value: 5 },
      ],
    });
    await open(page, id);
    await change(request, id, {
      tags: [5],
      custom_fields: [
        { field: 6, value: 7 },
        { field: 7, value: 2.5 },
      ],
    });
    await add(page, 'Remarks');
    await field(page, 'Remarks').fill('Mine');
    await page.getByRole('combobox', { name: 'Tags' }).fill('Warranty');
    await page.keyboard.press('Enter');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 2: 'Mine', 6: 7, 7: 2.5 });
    expect((await stored(request, id)).tags.sort()).toEqual([5, 8]);
    await expect(field(page, 'Contract number')).toHaveCount(0);
    await expect(field(page, 'Floor area')).toHaveValue('2.5');
  });

  test('begins again when somebody else saves in the middle of it', async ({ page, request }) => {
    const id = ownDocument(214);
    await change(request, id, { custom_fields: [{ field: 1, value: 'K-1' }] });
    await open(page, id);
    let isFirst = true;
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() === 'PATCH' && isFirst) {
        isFirst = false;
        await change(request, id, {
          custom_fields: [
            { field: 1, value: 'K-1' },
            { field: 6, value: 7 },
          ],
        });
      }
      await route.fallback();
    });
    await field(page, 'Contract number').fill('K-2');
    await saves(page);
    expect(isFirst).toBe(false);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-2', 6: 7 });
  });

  test('asks when both have changed the same custom field', async ({ page, request }) => {
    const id = ownDocument(215);
    await change(request, id, {
      custom_fields: [
        { field: 8, value: 'EUR1.00' },
        { field: 1, value: 'K-1' },
      ],
    });
    const changes = await open(page, id);
    await field(page, 'Amount').fill('2');
    await removeField(page, 'Contract number').click();
    await change(request, id, {
      custom_fields: [
        { field: 8, value: 'EUR3.00' },
        { field: 1, value: 'K-3' },
      ],
    });
    await save(page).click();
    const amount = page.getByRole('group', { name: /Somebody else has saved: \W*€3.00/ });
    const number = page.getByRole('group', { name: /Somebody else has saved: \W*K-3/ });
    await expect(amount).toBeFocused();
    await expect(page.getByText(/You have removed the field \W*Contract number/)).toBeVisible();
    expect(changes).toEqual([]);
    await amount.getByRole('button', { name: 'Keep my entry' }).click();
    await number.getByRole('button', { name: 'Use this' }).click();
    await expect(field(page, 'Contract number')).toHaveValue('K-3');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-3', 8: 'EUR2.00' });
  });
});

test.describe('tags', () => {
  test('come with their parents, and go with them', async ({ page, request }) => {
    const id = ownDocument(216);
    await change(request, id, { tags: [4] });
    await open(page, id);
    const tags = chosen(page, 'Tags');
    const input = page.getByRole('combobox', { name: 'Tags' });
    // The names of the parents are enough to find a tag.
    await input.fill('flat appl');
    await expect(page.getByRole('option')).toHaveCount(1);
    await input.press('Enter');
    await expect(tags).toHaveCount(4);
    for (const name of ['House', 'Flat', 'Kitchen', 'Appliances'])
      await expect(tags.filter({ hasText: name })).toHaveCount(1);
    await tags.filter({ hasText: 'Kitchen' }).getByRole('button', { name: 'Remove' }).click();
    // No other tag needs the parent.
    await expect(tags).toHaveText(['House']);
    await input.fill('appliances');
    await input.press('Enter');
    await expect(tags).toHaveCount(4);
    // Backspace in the empty field takes the last one away.
    await input.press('Backspace');
    await expect(tags).not.toHaveCount(4);
    await expect(tags.filter({ hasText: 'House' })).toHaveCount(1);
    await input.fill('appliances');
    await input.press('Enter');
    await saves(page);
    expect((await stored(request, id)).tags.sort((one, other) => one - other)).toEqual([4, 10, 11, 12]);
  });

  test('that the user may not see stay, and only a confirmed question removes them', async ({
    page,
    request,
  }) => {
    const id = ownDocument(217);
    await change(request, id, { tags: [2, 4, 5] });
    await page.route('**/api/tags/*', async (route) => {
      const answer = await (await route.fetch()).json();
      const results = answer.results.filter((tag: { id: number }) => tag.id !== 2 && tag.id !== 5);
      await route.fulfill({ json: { ...answer, results } });
    });
    const changes = await open(page, id);
    const tags = chosen(page, 'Tags');
    const hidden = tags.filter({ hasText: /2\W* private tags/ });
    await expect(hidden).toBeVisible();
    await page.getByRole('combobox', { name: 'Tags' }).fill('Warranty');
    await page.keyboard.press('Enter');
    await tags.filter({ hasText: 'House' }).getByRole('button', { name: 'Remove' }).click();
    await saves(page);
    expect((await stored(request, id)).tags.sort()).toEqual([2, 5, 8]);

    await hidden.getByRole('button', { name: 'Remove' }).click();
    const question = page.getByRole('alertdialog', { name: 'Remove what you cannot see?' });
    await expect(question).toContainText('you cannot add it again');
    await question.getByRole('button', { name: 'Cancel' }).click();
    await expect(hidden).toBeVisible();
    await expect(save(page)).toBeDisabled();
    await hidden.getByRole('button', { name: 'Remove' }).click();
    await question.getByRole('button', { name: 'Remove' }).click();
    await expect(hidden).toHaveCount(0);
    await expect(page.getByRole('combobox', { name: 'Tags' })).toBeFocused();
    await saves(page);
    expect(changes.at(-1)).toEqual({ tags: [8], remove_tags: [2, 5] });
    expect((await stored(request, id)).tags).toEqual([8]);
  });
});

test.describe('links to documents', () => {
  test('that the user may not see stay', async ({ page, request }) => {
    const id = ownDocument(218);
    await change(request, id, { custom_fields: [{ field: 9, value: [2, 3] }] });
    await page.route(/api\/documents\/\?.*id__in=/, async (route) => {
      const answer = await (await route.fetch()).json();
      const results = answer.results.filter((one: Document) => one.id !== 3);
      await route.fulfill({ json: { ...answer, count: results.length, results } });
    });
    const changes = await open(page, id);
    const links = chosen(page, 'Belongs to');
    await expect(links.filter({ hasText: /1\W* document that is not available/ })).toBeVisible();
    await title(page).fill('With links');
    await saves(page);
    expect(changes).toEqual([{ title: 'With links' }]);
    const target = await stored(request, 5);
    await page.getByRole('combobox', { name: 'Belongs to' }).fill(target.title);
    await page.getByRole('option', { name: target.title, exact: true }).first().click();
    await page.keyboard.press('Escape');
    await links.first().getByRole('button', { name: 'Remove' }).click();
    await saves(page);
    const { 9: value } = await valuesOf(request, id);
    expect(value).toHaveLength(2);
    expect(value).toContain(3);
    expect(value).not.toContain(2);
  });

  test('open in a new tab, and the search offers neither the document itself nor one that must not change', async ({
    page,
    request,
  }) => {
    const id = ownDocument(219);
    const name = `Attachment ${Math.random()}`;
    await change(request, id, { title: name, custom_fields: [{ field: 9, value: [2] }] });
    await change(request, ownDocument(220), { title: `${name} one` });
    await change(request, ownDocument(221), { title: `${name} two` });
    await page.route(/api\/documents\/\?.*title_search=/, async (route) => {
      const answer = await (await route.fetch()).json();
      for (const one of answer.results) if (one.id === ownDocument(221)) one.user_can_change = false;
      await route.fulfill({ json: answer });
    });
    await open(page, id);
    await expect(chosen(page, 'Belongs to')).toHaveAttribute('data-href', /\/documents\/2\/details$/);
    const input = page.getByRole('combobox', { name: 'Belongs to' });
    await input.fill('A');
    await expect(page.getByText(/Type at least \W*2\W* letters/)).toBeVisible();
    await input.fill(name);
    await expect(page.getByRole('option')).toHaveText([`${name} one`]);
    await expect(page.getByText(/\W*1\W* document is not here, because you may not change it/)).toBeVisible();
  });
});

test.describe('the list of documents', () => {
  /** The requests of the page for the names of fields and for titles. */
  const extraRequests = (page: Page): string[] => {
    const sent: string[] = [];
    page.on('request', (request) => {
      if (/custom_fields\/|fields=id(%2C|,)title(&|$)/.test(request.url())) sent.push(request.url());
    });
    return sent;
  };

  test('shows the custom fields that the user switches on, and remembers them', async ({ page, request }) => {
    const id = ownDocument(222);
    await change(request, id, { custom_fields: allValues });
    const sent = extraRequests(page);
    await page.goto(`documents?id__in=${id}`);
    const card = page.locator('[data-document]');
    await expect(card).toHaveCount(1);
    await page.waitForLoadState('networkidle');
    expect(sent.filter((address) => address.includes('custom_fields/'))).toEqual([]);
    await page.getByRole('button', { name: 'Display' }).click();
    for (const name of ['Amount', 'Remarks', 'Belongs to'])
      await page.getByRole('menuitemcheckbox', { name }).click();
    await page.keyboard.press('Escape');
    await expect(card).toContainText(/Amount\W*€99.90/);
    await expect(card).toContainText('The first line and t…');
    await expect(card.getByRole('link', { name: (await stored(request, 2)).title })).toBeVisible();
    await page.getByRole('radio', { name: 'Table' }).click();
    await expect(page.getByRole('columnheader', { name: 'Amount' })).toBeVisible();
    await expect(page.getByRole('row').filter({ hasText: '€99.90' })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('columnheader', { name: 'Remarks' })).toBeVisible();
  });

  test('has the values in the form of each type', async ({ page, request }) => {
    const id = ownDocument(223);
    await change(request, id, { custom_fields: allValues });
    await showCustom(page, 'table');
    await page.goto(`documents?id__in=${id}`);
    const row = page.locator('[data-document]');
    for (const words of ['K-1', 'The first line and t…', 'Dec 31, 9999', '48211', '12.75', '€99.90', 'Paid'])
      await expect(row.getByText(words, { exact: true })).toBeVisible();
    await expect(row.getByRole('link', { name: 'https://example.test/contract' })).toBeVisible();
    await expect(row.getByRole('gridcell').filter({ hasText: /^Yes$/ })).toBeVisible();
    const link = row.getByRole('link', { name: (await stored(request, 2)).title }).first();
    await expect(link).toHaveAttribute('href', /\/documents\/2\/details$/);
  });

  test('asks once for all rows, and not for each one', async ({ page }) => {
    const sent = extraRequests(page);
    await showCustom(page, 'table');
    // Every row has a link to three documents.
    const ids = Array.from({ length: 50 }, (_, index) => 17 * (index + 1));
    await asUser(page, { settings: { documentListSize: 50 } });
    await page.goto(`documents?id__in=${ids.join()}`);
    await expect(page.locator('[data-document]')).toHaveCount(50);
    await expect(page.locator('[data-document] a[href$="/documents/16/details"]')).toBeVisible();
    await page.waitForLoadState('networkidle');
    expect(sent.filter((address) => address.includes('custom_fields/'))).toHaveLength(1);
    expect(sent.filter((address) => !address.includes('custom_fields/'))).toHaveLength(1);
  });

  test('shows only the name of a field without a value on a card', async ({ page, request }) => {
    const id = ownDocument(224);
    await change(request, id, { custom_fields: [{ field: 1, value: null }] });
    await showCustom(page, 'smallCards');
    await page.goto(`documents?id__in=${id}`);
    await expect(page.locator('[data-document]').getByText('Contract number', { exact: true })).toBeVisible();
    await expect(page.locator('[data-document]').getByText('Amount')).toHaveCount(0);
  });
});

test('a change of somebody else appears in a custom field that the user did not touch', async ({
  page,
  request,
}) => {
  const id = ownDocument(225);
  await change(request, id, { custom_fields: [{ field: 1, value: 'K-1' }] });
  await open(page, id);
  await title(page).fill('Mine');
  await change(request, id, { custom_fields: [{ field: 1, value: 'K-2' }] });
  await comeBack(page);
  await expect(field(page, 'Contract number')).toHaveValue('K-2');
  await expect(title(page)).toHaveValue('Mine');
});

test.use({ expectedMessages: [/400|409/] });

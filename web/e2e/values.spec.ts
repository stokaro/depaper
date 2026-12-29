import type { APIRequestContext, Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import {
  asUser,
  comeBack,
  expect,
  liveAddress,
  muchLater,
  ownArchive,
  ownDocument,
  requestsOf,
  sentChanges,
  test,
} from './test.ts';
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

  test('keep a currency as the user has typed it, and stop the save when it is none', async ({
    page,
    request,
  }) => {
    const id = ownDocument(250);
    await change(request, id, { custom_fields: [{ field: 8, value: 'EUR5.00' }] });
    const changes = await open(page, id);
    const currency = section(page).getByRole('textbox', { name: /^Currency:/ });
    for (const [typed, shown] of [
      ['euro', 'EURO'],
      ['US$', 'US$'],
      ['e u', 'E U'],
    ] as const) {
      await currency.fill(typed);
      await expect(currency).toHaveValue(shown);
      // Nothing is wrong while the user still types.
      await expect(field(page, 'Amount')).not.toHaveAttribute('aria-invalid', 'true');
      await title(page).click();
      await expect(currency).toHaveAttribute('aria-invalid', 'true');
      await expect(field(page, 'Amount')).toHaveAccessibleDescription(/three letters/);
      await save(page).click();
      await expect(page.getByRole('alert').filter({ hasText: 'Amount' })).toBeVisible();
      await expect(currency).toHaveValue(shown);
      await expect(field(page, 'Amount')).toHaveValue('5.00');
    }
    expect(changes).toEqual([]);
    await currency.fill(' usd ');
    await saves(page);
    await expect(currency).toHaveValue('USD');
    expect(changes).toEqual([{ custom_fields: [{ field: 8, value: 'USD5.00' }] }]);

    // Also without an amount, an entry that is no currency does not go away in silence.
    await field(page, 'Amount').fill('');
    await currency.fill('EURO');
    await save(page).click();
    await expect(field(page, 'Amount')).toHaveAccessibleDescription(/three letters/);
    await currency.fill('');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 8: null });
  });

  test('show a stored amount in an unknown form as it is, and keep it', async ({ page, request }) => {
    const id = ownDocument(251);
    // The real server accepts such an amount no more, but it keeps the ones of an old installation.
    await change(request, id, { custom_fields: [{ field: 8, value: '1,234.567 EUR' }] });
    const changes = await open(page, id);
    await expect(field(page, 'Amount')).toHaveValue('1,234.567 EUR');
    await expect(field(page, 'Amount')).toHaveAccessibleDescription(/a form that Depaper does not know/);
    await field(page, 'Amount').focus();
    await title(page).fill('Another title');
    await saves(page);
    await add(page, 'Contract number');
    await field(page, 'Contract number').fill('K-1');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-1', 8: '1,234.567 EUR' });
    expect(changes).toHaveLength(2);
    await expect(field(page, 'Amount')).toHaveValue('1,234.567 EUR');

    await field(page, 'Amount').fill('1,234.57');
    await section(page)
      .getByRole('textbox', { name: /^Currency:/ })
      .fill('eur');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-1', 8: 'EUR1234.57' });
  });

  test('that somebody deletes keep the entry to copy, and the rest is saved', async ({ page, request }) => {
    const id = ownDocument(252);
    const create = async (name: string) =>
      (await request.post('api/custom_fields/', { data: { name, data_type: 'string' } })).json();
    const mark = `${test.info().project.name} ${Math.random()}`;
    // All tests share the list of fields. These names come last in it, so the first ones are the same for everybody.
    const [before, added] = [await create(`Zz before ${mark}`), await create(`Zz added ${mark}`)];
    const only = await create(`Zz only ${mark}`);
    await change(request, id, { custom_fields: [{ field: before.id, value: 'old' }] });
    const changes = await open(page, id);
    // Without anything else, nothing is saved, and the page does not say so.
    await add(page, only.name);
    await field(page, only.name).fill('Nobody can save this');
    expect((await request.delete(`api/custom_fields/${only.id}/`)).ok()).toBe(true);
    await save(page).click();
    await expect(page.getByText(/^The custom field .* was deleted/)).toBeVisible();
    await expect(save(page)).toBeDisabled();
    await expect(saved(page)).toHaveCount(0);
    await removeField(page, only.name).click();

    await add(page, added.name);
    await field(page, added.name).fill('Do not lose this');
    await field(page, before.name).fill('Do not lose that');
    await title(page).fill('Saved without the fields');
    for (const { id } of [before, added])
      expect((await request.delete(`api/custom_fields/${id}/`)).ok()).toBe(true);
    await saves(page);
    expect((await stored(request, id)).title).toBe('Saved without the fields');
    expect(changes.at(-1)).toEqual({ title: 'Saved without the fields' });

    await expect(page.getByText(/^These custom fields were deleted: /)).toBeVisible();
    for (const [name, entry] of [
      [added.name, 'Do not lose this'],
      [before.name, 'Do not lose that'],
    ]) {
      await expect(field(page, name)).toHaveValue(entry);
      await expect(field(page, name)).toHaveAttribute('readonly');
    }
    await expect(section(page).getByText(/You can still copy your entry/)).toHaveCount(2);
    await expect(save(page)).toBeDisabled();
    // Closing this document would lose the entries.
    await page.getByRole('button', { name: 'Back to the list' }).click();
    await page.getByRole('button', { name: 'Stay here' }).click();
    await removeField(page, added.name).click();
    await removeField(page, before.name).click();
    await expect(page.getByText(/custom fields? .*deleted/)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Discard' })).toBeDisabled();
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
    const sent = sentChanges(page);
    await title(page).fill('Not saved yet');
    await page.getByRole('button', { name: 'Add a field' }).click();
    await search(page).fill(name);
    await page.getByRole('button', { name: /^Create/ }).click();
    const dialog = page.getByRole('dialog', { name: 'New custom field' });
    await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue(name);
    await dialog.getByRole('button', { name: /Type$/ }).click();
    await page.getByRole('option', { name: 'Choice' }).click();
    await expect(dialog.getByRole('button', { name: 'Create' })).toBeDisabled();
    await dialog.getByRole('textbox', { name: /^Choice \W*1\W*$/ }).fill('Cellar');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Attic');
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(dialog).toHaveCount(0);
    const choice = page.getByRole('combobox', { name });
    await expect(choice).toBeFocused();
    // The dialog has its own form, and "Create" does not save the document behind it.
    expect(sent).toEqual([]);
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

  test('keeps the tags of somebody else when the answer is faster than the page', async ({
    page,
    request,
  }) => {
    const id = ownDocument(270);
    await change(request, id, { tags: [4] });
    await page.clock.install();
    await open(page, id);
    await change(request, id, { tags: [5] });
    await page.getByRole('combobox', { name: 'Tags' }).fill('Warranty');
    await page.keyboard.press('Enter');
    await expect(chosen(page, 'Tags')).toHaveCount(2);
    // The page draws what it has read with a timer. This one waits until the save has its answer.
    await page.clock.pauseAt(Date.now() + 60_000);
    const answer = page.waitForResponse((one) => one.request().method() === 'PATCH');
    await save(page).click();
    await (await answer).finished();
    await page.clock.resume();
    await expect(saved(page)).toBeVisible();
    await expect(save(page)).toBeDisabled();
    await expect(chosen(page, 'Tags').filter({ hasText: 'House' })).toHaveCount(0);
    expect((await stored(request, id)).tags.sort()).toEqual([5, 8]);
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

test.describe('a script that does not load', () => {
  test.use({
    expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|dynamically imported/],
  });

  test('leaves the page and all entries alone, and comes at the next try', async ({ page, request }) => {
    const id = ownDocument(245);
    await open(page, id);
    const scripts = ['**/document-links-field*.js', '**/month-calendar*.js', '**/pdf-viewer*.js'];
    for (const script of scripts) await page.route(script, (route) => route.abort());
    await title(page).fill('Do not lose this');
    await add(page, 'Contract number', 'Belongs to');
    const broken = section(page).getByRole('alert').filter({ hasText: 'Belongs to' });
    await expect(broken).toContainText('This part of the page did not load.');
    await field(page, 'Contract number').fill('K-1');
    await expect(title(page)).toHaveValue('Do not lose this');

    await page
      .getByRole('button', { name: /^Show calendar/ })
      .first()
      .click();
    const calendar = page.getByRole('dialog');
    await expect(calendar.getByRole('alert')).toContainText('did not load');
    await page.unroute('**/month-calendar*.js');
    await calendar.getByRole('button', { name: 'Try again' }).click();
    await expect(calendar.getByRole('grid')).toBeVisible();
    await page.keyboard.press('Escape');

    // With the keyboard, the focus stays at the button until the part is there, and then goes into it.
    const again = broken.getByRole('button', { name: 'Try again' });
    const missing = page.waitForEvent('requestfailed', (one) => one.url().includes('document-links-field'));
    await again.press('Enter');
    await missing;
    await expect(broken).toContainText('did not load');
    await expect(again).toBeFocused();
    await page.unroute('**/document-links-field*.js');
    await page.keyboard.press('Enter');
    await expect(section(page).getByRole('combobox', { name: 'Belongs to' })).toBeFocused();
    await expect(field(page, 'Contract number')).toHaveValue('K-1');
    await saves(page);
    expect(await valuesOf(request, id)).toEqual({ 1: 'K-1', 9: null });
  });

  test('for the pages of a file has its own message in their place', async ({ page }) => {
    await page.route('**/pdf-viewer*.js', (route) => route.abort());
    await open(page, ownDocument(246));
    await title(page).fill('Do not lose this');
    const preview = page.getByRole('region', { name: 'Preview' });
    await expect(preview.getByRole('alert')).toContainText('did not load');
    await page.unroute('**/pdf-viewer*.js');
    await preview.getByRole('button', { name: 'Try again' }).press('Enter');
    await expect(preview.getByRole('region', { name: /^Page/ }).first()).toBeVisible();
    await expect.poll(() => preview.evaluate((one) => one.contains(document.activeElement))).toBe(true);
    await expect(title(page)).toHaveValue('Do not lose this');
  });
});

test.describe('a save without an answer', () => {
  test.use({ expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|access control/] });
  const unanswered = (page: Page) => page.getByRole('alert').filter({ hasText: 'nobody knows yet' });

  test('is a success when the server has the changes', async ({ page, request }) => {
    const id = ownDocument(247);
    await change(request, id, { tags: [8] });
    const changes = await open(page, id);
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      await route.fetch();
      await route.abort();
    });
    await title(page).fill('The server has it');
    await page.getByRole('combobox', { name: 'Tags' }).fill('Kitchen');
    await page.keyboard.press('Enter');
    await saves(page);
    await expect(unanswered(page)).toHaveCount(0);
    await expect(chosen(page, 'Tags')).toHaveCount(3);
    expect(changes).toHaveLength(1);
    expect((await stored(request, id)).title).toBe('The server has it');
  });

  test('keeps the entries when the server does not have them, and says what is known', async ({
    page,
    request,
  }) => {
    const id = ownDocument(248);
    const changes = await open(page, id);
    await page.route(requestsOf(id), (route) =>
      route.request().method() === 'PATCH' ? route.abort() : route.fallback(),
    );
    await title(page).fill('On its way');
    await save(page).click();
    await expect(unanswered(page)).toBeVisible();
    await expect(page.getByText('Nothing was saved')).toHaveCount(0);
    await expect(saved(page)).toHaveCount(0);
    await expect(title(page)).toHaveValue('On its way');
    await page.unroute(requestsOf(id));
    await unanswered(page).getByRole('button', { name: 'Try again' }).press('Enter');
    await expect(saved(page)).toBeVisible();
    await expect(save(page)).toBeFocused();
    expect(changes).toHaveLength(2);
    expect((await stored(request, id)).title).toBe('On its way');
  });

  test('can be tried again after the user has typed the old value', async ({ page, request }) => {
    const id = ownDocument(268);
    await change(request, id, { title: 'Old' });
    await open(page, id);
    let isAway = false;
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() === 'PATCH' && !isAway) {
        isAway = true;
        await route.fetch();
        return route.abort();
      }
      return isAway ? route.abort() : route.fallback();
    });
    await title(page).fill('New');
    await save(page).click();
    await expect(unanswered(page)).toBeVisible();
    await title(page).fill('Old');
    const again = unanswered(page).getByRole('button', { name: 'Try again' });
    const asked = page.waitForEvent('requestfailed', (one) => one.url().includes(`/api/documents/${id}/`));
    await again.click();
    await asked;
    // The server is still away, so nobody knows more.
    await expect(unanswered(page)).toBeVisible();
    await page.unroute(requestsOf(id));
    // The page also asks by itself. It finds the lost change, so the old value is a new one now.
    await comeBack(page);
    await expect(unanswered(page)).toHaveCount(0);
    await expect(title(page)).toHaveValue('Old');
    await saves(page);
    expect((await stored(request, id)).title).toBe('Old');
  });

  test('turns out to be one later, and what the user has typed since is no conflict', async ({
    page,
    request,
  }) => {
    const id = ownDocument(249);
    await open(page, id);
    let isAway = false;
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() === 'PATCH' && !isAway) {
        isAway = true;
        await route.fetch();
        return route.abort();
      }
      return isAway ? route.abort() : route.fallback();
    });
    await title(page).fill('Sent without an answer');
    await save(page).click();
    await expect(unanswered(page)).toBeVisible();
    await title(page).fill('Typed since then');
    await page.unroute(requestsOf(id));
    await comeBack(page);
    await expect(unanswered(page)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Keep my entry' })).toHaveCount(0);
    await expect(title(page)).toHaveValue('Typed since then');
    await saves(page);
    expect((await stored(request, id)).title).toBe('Typed since then');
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

  test('that came below a removed one are a question, and nothing goes away in silence', async ({
    page,
    request,
  }) => {
    const id = ownDocument(239);
    await change(request, id, { tags: [8, 10] });
    const changes = await open(page, id);
    const tags = chosen(page, 'Tags');
    await tags.filter({ hasText: 'Flat' }).getByRole('button', { name: 'Remove' }).click();
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await change(request, id, { tags: [8, 10, 11] });
    await save(page).click();
    // The page goes to the question.
    const question = page.getByRole('group', {
      name: /^New in the meantime: \W*Kitchen\W* belongs to \W*Flat\W*, which you have removed/,
    });
    await expect(question).toBeFocused();
    await expect(
      page.getByRole('alert').filter({ hasText: /Decide first what to keep: \W*Tags/ }),
    ).toBeVisible();
    await question.getByRole('button', { name: 'Keep all of them' }).click();
    await expect(question).toHaveCount(0);
    await expect(tags).toHaveCount(3);
    await expect(save(page)).toBeDisabled();
    expect(changes).toEqual([]);

    // The user sees the new tag now, so its removal is no surprise.
    await tags.filter({ hasText: 'Flat' }).getByRole('button', { name: 'Remove' }).click();
    await expect(tags).toHaveText(['Warranty']);
    await saves(page);
    expect(changes).toEqual([{ tags: [8], expected_removed_tags: [10, 11] }]);
    await expect(page.getByText(/^Removed together/)).toHaveCount(0);
  });

  test('that the page has heard of before the save have their names, and are a question too', async ({
    page,
    request,
  }) => {
    const id = ownDocument(273);
    await change(request, id, { tags: [8, 10] });
    const kitchen: { isNew: boolean } = { isNew: true };
    // The names on the page are older than the tag.
    await page.route('**/api/tags/*', async (route) => {
      const answer = await (await route.fetch()).json();
      const results = answer.results.filter((tag: { id: number }) => tag.id !== 11 || !kitchen.isNew);
      await route.fulfill({ json: { ...answer, count: results.length, results } });
    });
    const changes = await open(page, id);
    const tags = chosen(page, 'Tags');
    await tags.filter({ hasText: 'Flat' }).getByRole('button', { name: 'Remove' }).click();
    kitchen.isNew = false;
    await change(request, id, { tags: [8, 10, 11] });
    await comeBack(page);
    await expect(tags.filter({ hasText: 'Kitchen' })).toBeVisible();
    await expect(tags.filter({ hasText: 'private' })).toHaveCount(0);
    await save(page).click();
    await expect(page.getByRole('group', { name: /^New in the meantime: \W*Kitchen/ })).toBeFocused();
    expect(changes).toEqual([]);
  });

  test.describe('in an own archive', () => {
    // Every page shows the tags, so a test that moves one needs an archive of its own.
    test.beforeEach(({ page }) => ownArchive(page));
    const id = 101;
    const [inbox, warranty, car, flat, kitchen] = [1, 8, 5, 10, 11];
    const move = async ({ request }: Page, tag: number, parent: number | null) =>
      expect((await request.patch(`api/tags/${tag}/`, { data: { parent } })).ok()).toBe(true);
    const removeTag = (page: Page, name: string) =>
      chosen(page, 'Tags').filter({ hasText: name }).getByRole('button', { name: 'Remove' }).click();
    const left = (page: Page) =>
      page.getByRole('group', {
        name: /^New in the meantime: \W*Car\W* belongs to \W*Flat\W*, which you have removed/,
      });

    for (const [when, pause] of [
      ['at the moment of the save', 0],
      ['300 ms before the save', 300],
      ['3 seconds before the save', 3000],
    ] as const)
      test(`that somebody moves below a removed one ${when} are a question`, async ({ page }) => {
        await change(page.request, id, { tags: [warranty, car, flat] });
        const changes = await open(page, id);
        const asked = page.waitForResponse('**/api/tags/*');
        await removeTag(page, 'Flat');
        // The page looks at the tree now, and this one is still the old one.
        await asked;
        await move(page, car, flat);
        await page.waitForTimeout(pause);
        await save(page).click();
        await expect(left(page)).toBeFocused();
        expect(changes).toEqual([]);
        await left(page).getByRole('button', { name: 'Remove all of them' }).click();
        await saves(page);
        expect((await stored(page.request, id)).tags).toEqual([warranty]);
        await expect(page.getByText(/^Removed together/)).toHaveCount(0);
      });

    test('checks the confirmed removals again when a tag moves during the save', async ({ page }) => {
      await change(page.request, id, { tags: [warranty, car, flat] });
      await open(page, id);
      await removeTag(page, 'Flat');
      const sent: number[][] = [];
      await page.route(requestsOf(id), async (route) => {
        if (route.request().method() !== 'PATCH') return route.fallback();
        sent.push(route.request().postDataJSON().expected_removed_tags);
        if (sent.length !== 1) return route.fallback();
        await move(page, car, flat);
        await route.fulfill({ status: 409, json: { detail: 'The tags changed.' } });
      });
      await save(page).click();
      await expect(left(page)).toBeFocused();
      expect(sent).toEqual([[flat]]);
      await left(page).getByRole('button', { name: 'Remove all of them' }).click();
      await saves(page);
      expect(sent).toHaveLength(2);
      expect(new Set(sent[1])).toEqual(new Set([car, flat]));
      expect((await stored(page.request, id)).tags).toEqual([warranty]);
    });

    test('that somebody has moved long ago are a question before the save', async ({ page }) => {
      await change(page.request, id, { tags: [warranty, car, flat] });
      const changes = await open(page, id);
      await expect(chosen(page, 'Tags')).toHaveCount(3);
      // No message tells the open page.
      await move(page, car, flat);
      await removeTag(page, 'Flat');
      await expect(left(page)).toBeVisible();
      await left(page).getByRole('button', { name: 'Keep all of them' }).click();
      await expect(chosen(page, 'Tags')).toHaveCount(3);
      await expect(save(page)).toBeDisabled();
      expect(changes).toEqual([]);
    });

    for (const hidden of [true, false])
      test(`rechecks automatic inbox removal after a conflict with a ${hidden ? 'private' : 'new'} inbox tag`, async ({
        page,
      }) => {
        await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
        await change(page.request, id, { tags: [inbox] });
        let fresh = false;
        await page.route('**/api/tags/*', async (route) => {
          const answer = await (await route.fetch()).json();
          const results = answer.results
            .filter((one: { id: number }) => !hidden || one.id !== inbox)
            .map((one: { id: number }) => (one.id === inbox ? { ...one, is_inbox_tag: fresh } : one));
          await route.fulfill({ json: { ...answer, count: results.length, results } });
        });
        await open(page, id);
        await expect(
          chosen(page, 'Tags').filter({ hasText: hidden ? /private tag/ : /Inbox/ }),
        ).toBeVisible();
        await title(page).fill('Another title');
        const sent: number[][] = [];
        await page.route(requestsOf(id), async (route) => {
          if (route.request().method() !== 'PATCH') return route.fallback();
          const data = route.request().postDataJSON();
          sent.push(data.expected_removed_tags ?? []);
          fresh = true;
          if (data.remove_inbox_tags && !data.expected_removed_tags?.includes(inbox))
            return route.fulfill({ status: 409, json: { detail: 'The tags changed.' } });
          return route.fallback();
        });
        await saves(page);
        expect(sent).toEqual([[], hidden ? [] : [inbox]]);
        expect((await stored(page.request, id)).tags).toEqual(hidden ? [inbox] : []);
        if (hidden) await expect(page.getByText(/Skipped automatic inbox tag removal/).first()).toBeVisible();
      });

    test('below the inbox tag have their names before a save takes them away with it', async ({ page }) => {
      await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
      await move(page, car, inbox);
      await change(page.request, id, { tags: [inbox, warranty, car] });
      const changes = await open(page, id);
      const words = page.getByText(/These? tags? lies? below \W*Inbox\W* and (is|are) removed too/);
      await expect(page.getByText('Your settings take inbox tags away')).toHaveCount(0);
      await title(page).fill('Another title');
      const note = page.getByText(/^Your settings take inbox tags away with each save\./);
      await expect(note).toContainText(/This tag lies below \W*Inbox\W* and is removed too: \W*Car/);

      // One more tag comes below the inbox tag, and the page has not heard of it.
      await move(page, warranty, inbox);
      await save(page).click();
      await expect(
        page.getByText('would also remove a tag below an inbox tag that this page had not named'),
      ).toBeVisible();
      await expect(note).toContainText(/removed too: \W*(Car, Warranty|Warranty, Car)/);
      await expect(words).toHaveCount(1);
      expect(changes).toEqual([]);
      await saves(page);
      expect((await stored(page.request, id)).tags).toEqual([]);
      const together = page.getByRole('status').filter({ hasText: /Removed together with \W*Inbox/ });
      await expect(together).toContainText('Car');
      await expect(together).toContainText('Warranty');
      await expect(page.getByText(/Removed by the server/)).toHaveCount(0);
      await expect(note).toHaveCount(0);
    });

    test('that have not loaded yet are no news of somebody else before a save', async ({ page }) => {
      await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
      await move(page, car, inbox);
      await change(page.request, id, { tags: [inbox, warranty, car] });
      let isFirst = true;
      let release = () => {};
      const isFree = new Promise<void>((done) => {
        release = done;
      });
      await page.route('**/api/tags/*', async (route) => {
        const isHeld = isFirst;
        isFirst = false;
        if (isHeld) await isFree;
        await route.continue();
      });
      const changes = await open(page, id);
      await title(page).fill('Another title');
      await save(page).click();
      await expect(page.getByText('that this page had not named before')).toBeVisible();
      await expect(page.getByText('In the meantime')).toHaveCount(0);
      expect(changes).toEqual([]);
      release();
      await saves(page);
      expect((await stored(page.request, id)).tags).toEqual([warranty]);
    });

    test.describe('whose names fail once', () => {
      test.use({ expectedMessages: [/500/] });

      test('have them after the next change of the document', async ({ page }) => {
        // First, the lists on the page are older than the tag and the field. Then they do not load.
        let state: 'old' | 'broken' | 'new' = 'old';
        for (const [address, missing] of [
          ['**/api/tags/*', kitchen],
          ['**/api/custom_fields/*', 1],
        ] as const)
          await page.route(address, async (route) => {
            // The page asks again by itself much later. So only the next change can bring the names in time.
            if (state === 'broken')
              return route.fulfill({ status: 500, headers: muchLater, json: { detail: 'Broken' } });
            const answer = await (await route.fetch()).json();
            const results = answer.results.filter(
              (one: { id: number }) => one.id !== missing || state === 'new',
            );
            return route.fulfill({ json: { ...answer, count: results.length, results } });
          });
        await open(page, id);
        const tags = chosen(page, 'Tags');
        state = 'broken';
        const custom_fields = [{ field: 1, value: null }];
        await change(page.request, id, { tags: [warranty, flat, kitchen], custom_fields });
        await comeBack(page);
        await expect(tags.filter({ hasText: /1\W* private tag/ })).toBeVisible();
        const again = page.getByRole('button', { name: 'Try again' });
        await expect(again).not.toHaveCount(0);
        state = 'new';
        // It comes through the live connection. Coming back to the page would load the names in any case.
        const data = { documents: [id], method: 'set_document_type', parameters: { document_type: 1 } };
        expect((await page.request.post('api/documents/bulk_edit/', { data })).ok()).toBe(true);
        await expect(page.getByRole('combobox', { name: 'Document type' })).not.toHaveValue('');
        await expect(tags.filter({ hasText: 'Kitchen' })).toBeVisible();
        await expect(tags.filter({ hasText: 'private' })).toHaveCount(0);
        await expect(section(page).getByRole('button', { name: /^Remove the field/ })).toHaveCount(1);
        await expect(again).toHaveCount(0);
      });
    });
  });

  test.describe('whose names do not load', () => {
    test.use({ expectedMessages: [/500/] });

    test('stop a save that removes another one, and nothing else', async ({ page, request }) => {
      const id = ownDocument(274);
      // The names come last in each list of tags, because the tags stay for the other tests.
      const create = async (name: string, parent: number | null) =>
        (await (await request.post('api/tags/', { data: { name: `Zz ${name} ${id}`, parent } })).json()).id;
      const upper = await create('Upper', null);
      await change(request, id, { tags: [8, upper] });
      const changes = await open(page, id);
      const tags = chosen(page, 'Tags');
      await expect(tags.filter({ hasText: 'Zz Upper' })).toBeVisible();
      let isBroken = true;
      let asked = 0;
      await page.route('**/api/tags/*', async (route) => {
        asked += 1;
        if (isBroken) return route.fulfill({ status: 500, headers: muchLater, json: { detail: 'Broken' } });
        return route.continue();
      });
      const lower = await create('Lower', upper);
      await change(request, id, { tags: [8, upper, lower] });
      await comeBack(page);
      const unknown = tags.filter({ hasText: /1\W* private tag/ });
      await expect(unknown).toBeVisible();
      await title(page).fill('Another title');
      await saves(page);
      expect(changes).toHaveLength(1);

      await tags.filter({ hasText: 'Zz Upper' }).getByRole('button', { name: 'Remove' }).click();
      await save(page).click();
      const failure = page.getByRole('alert').filter({ hasText: 'the names of the tags did not load' });
      await expect(failure).toBeVisible();
      await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(1);
      expect(changes).toHaveLength(1);
      // The page does not ask again and again.
      const before = asked;
      await page.waitForTimeout(2000);
      expect(asked - before).toBeLessThan(3);
      isBroken = false;
      await failure.getByRole('button', { name: 'Try again' }).click();
      const question = page.getByRole('group', { name: /^New in the meantime: \W*Zz Lower/ });
      await expect(question).toBeFocused();
      await expect(failure).toHaveCount(0);
      expect(changes).toHaveLength(1);
      await question.getByRole('button', { name: 'Remove all of them' }).click();
      await saves(page);
      expect((await stored(request, id)).tags).toEqual([8]);
    });
  });

  test('below a private one are a question when the user removes it, and "keep" brings it back', async ({
    page,
    request,
  }) => {
    const id = ownDocument(265);
    await change(request, id, { tags: [8, 10, 11] });
    // The server gives the ID of a parent that the user may not see, but no name.
    await page.route('**/api/tags/*', async (route) => {
      const answer = await (await route.fetch()).json();
      const results = answer.results.filter((tag: { id: number }) => tag.id !== 10);
      await route.fulfill({ json: { ...answer, count: results.length, results } });
    });
    const changes = await open(page, id);
    const tags = chosen(page, 'Tags');
    const hidden = tags.filter({ hasText: /1\W* private tag/ });
    const remove = async () => {
      await hidden.getByRole('button', { name: 'Remove' }).click();
      await page
        .getByRole('alertdialog', { name: 'Remove what you cannot see?' })
        .getByRole('button', { name: 'Remove' })
        .click();
    };
    const question = page.getByRole('group', {
      name: /^\W*Kitchen\W* belongs to \W*1\W* private tag\W*, which you have removed/,
    });
    await remove();
    await expect(question).toBeVisible();
    await expect(page.getByText(/New in the meantime/)).toHaveCount(0);
    await question.getByRole('button', { name: 'Keep all of them' }).click();
    await expect(question).toHaveCount(0);
    await expect(hidden).toBeVisible();
    await expect(tags).toHaveCount(3);
    await expect(save(page)).toBeDisabled();

    await remove();
    await question.getByRole('button', { name: 'Remove all of them' }).click();
    await expect(tags).toHaveText(['Warranty']);
    await saves(page);
    expect(changes).toEqual([{ tags: [8], remove_tags: [10], expected_removed_tags: [10, 11] }]);
    expect((await stored(request, id)).tags).toEqual([8]);
  });

  test('that came below a removed one go away with it when the user says so', async ({ page, request }) => {
    const id = ownDocument(240);
    await change(request, id, { tags: [8, 10] });
    await open(page, id);
    const tags = chosen(page, 'Tags');
    await tags.filter({ hasText: 'Flat' }).getByRole('button', { name: 'Remove' }).click();
    await change(request, id, { tags: [5, 8, 10, 11] });
    await comeBack(page);
    await page.getByRole('button', { name: 'Remove all of them' }).click();
    await expect(tags.filter({ hasText: 'Kitchen' })).toHaveCount(0);
    await saves(page);
    // The other new tag has nothing to do with it.
    expect((await stored(request, id)).tags.sort()).toEqual([5, 8]);
  });

  test('that the server removes with a save are named, with the reason', async ({ page, request }) => {
    const id = ownDocument(241);
    await asUser(page, { settings: { document_editing: { remove_inbox_tags: true } } });
    await change(request, id, { tags: [1, 4] });
    await open(page, id);
    await title(page).fill('Not new anymore');
    await saves(page);
    const words = /Removed, because your settings take inbox tags away with each save: \W*Inbox/;
    await expect(page.getByRole('status').filter({ hasText: words })).toBeVisible();
    await expect(chosen(page, 'Tags')).toHaveText(['House']);

    // The page is gone after this save, so the popup says it.
    await change(request, id, { tags: [1, 4] });
    await title(page).fill('Not new for the second time');
    await page.getByRole('button', { name: 'Save and go to list' }).click();
    await expect(page).toHaveURL(/\/documents$/);
    const popup = page.getByRole('alertdialog').filter({ hasText: 'Not new for the second time' });
    await expect(popup).toContainText(words);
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
      await route.fulfill({ json: { ...answer, count: results.length, results } });
    });
    const changes = await open(page, id);
    const tags = chosen(page, 'Tags');
    const hidden = tags.filter({ hasText: /2\W* private tags/ });
    await expect(hidden).toBeVisible();
    await page.getByRole('combobox', { name: 'Tags' }).fill('Warranty');
    await page.keyboard.press('Enter');
    await tags.filter({ hasText: 'House' }).getByRole('button', { name: 'Remove' }).click();
    await saves(page);
    // A visible tag never comes into `remove_tags`: the server would remove hidden tags below it too.
    expect(changes).toEqual([{ tags: [2, 5, 8], expected_removed_tags: [4] }]);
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
    expect(changes.at(-1)).toEqual({ tags: [8], remove_tags: [2, 5], expected_removed_tags: [2, 5] });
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
    // The large archive is shared. A change from another test refreshes the titles
    // on purpose. Count only the requests for the initial page.
    await page.routeWebSocket(liveAddress, (socket) => socket.send(JSON.stringify({ type: 'heartbeat' })));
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

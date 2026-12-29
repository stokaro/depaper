import type { Locator, Page } from '@playwright/test';
import { asUser, expect, test } from './test.ts';

const menu = (page: Page) => page.getByRole('dialog', { name: 'Custom fields' });
const button = (place: Locator, name: string) => place.getByRole('button', { name, exact: true });
const current = (page: Page) => new URL(page.url()).searchParams.get('custom_field_query');
async function open(page: Page, query = '') {
  await page.setViewportSize({ width: 1550, height: 950 });
  await page.goto(`documents${query}`);
  const bar = page.getByRole('region', { name: 'Filters' });
  await button(bar, 'Custom fields').press('Enter');
  return menu(page);
}

async function choose(place: Locator, title: string, value: string) {
  await place
    .getByRole('button', { name: new RegExp(title) })
    .first()
    .press('Enter');
  await place.page().getByRole('option', { name: value, exact: true }).press('Enter');
}

test('builds a filter with the keyboard and keeps the last complete query during edits', async ({ page }) => {
  const sent: string[] = [];
  page.on('request', (request) => {
    const url = new URL(request.url());
    const query = url.searchParams.get('custom_field_query');
    if (url.pathname.endsWith('/api/documents/') && query) sent.push(query);
  });
  const panel = await open(page);
  await expect(panel.getByRole('button', { name: /Choose a field/ })).toBeFocused();
  await choose(panel, 'Choose a field', 'Amount');
  await expect.poll(() => current(page)).toBe('["OR",[[8,"exists",true]]]');
  await choose(panel, 'Has the field', 'At least');
  const amount = panel.getByRole('textbox', { name: 'Amount' });
  await amount.fill('12.50');
  await button(panel, 'Add a condition').press('Enter');
  await choose(panel, 'Choose a field', 'Checked');
  await choose(panel, 'Has the field', 'Equals');
  await choose(panel, 'Choose a value', 'Yes');
  await choose(panel, 'Any condition', 'All conditions');
  const complete = '["AND",[[8,"gte","12.50"],[5,"exact",true]]]';
  await expect.poll(() => current(page)).toBe(complete);
  await expect.poll(() => sent).toContain(complete);
  await amount.fill('');
  await expect(panel.getByRole('status')).toContainText('Complete');
  expect(current(page)).toBe(complete);
  expect(sent.every((text) => !text.includes('null') && !text.includes('""'))).toBe(true);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /Remove the filter: .*Custom fields/ }).click();
  await expect.poll(() => current(page)).toBeNull();
});

test('reads nested filters and deleted fields, and limits newly added conditions', async ({ page }) => {
  const query = '["AND",[["OR",[[999,"exists",true]]]]]';
  const panel = await open(page, `?${new URLSearchParams({ custom_field_query: query })}`);
  await expect(panel.getByText(/Unknown field.*999/)).toBeVisible();
  await choose(panel, 'All conditions', 'Not');
  await expect.poll(() => current(page)).toBe('["NOT",["OR",[[999,"exists",true]]]]');
  await button(panel, 'Remove condition').press('Enter');
  await expect.poll(() => current(page)).toBeNull();
  const add = button(panel, 'Add a condition');
  for (let n = 0; n < 4; n++) await add.click();
  await expect(add).toBeDisabled();
  await expect(panel.getByRole('button', { name: /Choose a field/ })).toHaveCount(5);
});

test('keeps a date relative across a reload and replaces a legacy rule only on edit', async ({ page }) => {
  const panel = await open(page, '?custom_fields__id__in=4,8');
  await expect(button(panel, 'Remove condition')).toHaveCount(2);
  expect(current(page)).toBeNull();
  await button(panel, 'Remove condition').last().click();
  await choose(panel, 'Has the field', 'On or after');
  await choose(panel, 'Specific day', 'In the past');
  await panel.getByRole('textbox', { name: 'Number' }).fill('30');
  await expect.poll(() => current(page)).toBe('["OR",[[4,"gte","30 days ago"]]]');
  expect(page.url()).not.toContain('custom_fields__id__in');
  await page.reload();
  await button(page.getByRole('region', { name: 'Filters' }), 'Custom fields').click();
  await expect(panel.getByRole('textbox', { name: 'Number' })).toHaveValue('30');
  await choose(panel, 'In the past', 'In the future');
  await choose(panel, 'Days', 'Weeks');
  await expect.poll(() => current(page)).toBe('["OR",[[4,"gte","in 30 weeks"]]]');
});

test('shows a rejected query and lets the user correct it', async ({ page, expectedMessages }) => {
  expectedMessages.push(/status of 400/);
  await page.route('**/api/documents/?*', (route) => {
    const params = new URL(route.request().url()).searchParams;
    if (params.get('custom_field_query')?.includes('payment-1'))
      return route.fulfill({ status: 400, json: { custom_field_query: ['Use another payment option.'] } });
    return route.fallback();
  });
  const panel = await open(page);
  await choose(panel, 'Choose a field', 'Payment');
  await choose(panel, 'Has the field', 'Is one of');
  const toggle = (name: string) =>
    panel.getByRole('checkbox', { name }).locator('xpath=ancestor::label').click();
  await toggle('Open');
  await expect(panel).toContainText('Use another payment option.');
  await toggle('Paid');
  await toggle('Open');
  await expect.poll(() => current(page)).toBe('["OR",[[10,"in",["payment-2"]]]]');
  await expect(panel).not.toContainText('Use another payment option.');
});

test.describe('a comma as the decimal sign', () => {
  test.use({ locale: 'de-DE' });
  test('puts both decimal places in the address', async ({ page }) => {
    await page.setViewportSize({ width: 1550, height: 950 });
    await page.goto('documents');
    await button(page.getByRole('region', { name: 'Filter' }), 'Eigene Felder').click();
    const panel = page.getByRole('dialog', { name: 'Eigene Felder' });
    await choose(panel, 'Feld auswählen', 'Amount');
    await choose(panel, 'Feld vorhanden', 'Mindestens');
    await panel.getByRole('textbox', { name: 'Amount' }).fill('12,50');
    await expect.poll(() => current(page)).toBe('["OR",[[8,"gte","12.50"]]]');
  });
});

test('lets the user remove a retired option from a list of choices', async ({ page }) => {
  const query = '["AND",[[10,"in",["payment-0","Paid"]]]]';
  const panel = await open(page, `?${new URLSearchParams({ custom_field_query: query })}`);
  const old = panel.getByRole('checkbox', { name: /payment-0/ });
  await expect(old).toBeChecked();
  await old.locator('xpath=ancestor::label').click();
  await expect.poll(() => current(page)).toBe('["AND",[[10,"in",["Paid"]]]]');
  await expect(old).toHaveCount(0);
});

test('keeps API values the editor cannot express while changing a sibling', async ({ page }) => {
  const parts = [
    [4, 'gte', '-3 years'],
    [1, 'exact', ''],
    [5, 'exact', 0],
    [9, 'contains', []],
    [6, 'gte', '5'],
  ];
  const query = JSON.stringify(['AND', parts]);
  const panel = await open(page, `?${new URLSearchParams({ custom_field_query: query })}`);
  await expect(panel).toContainText('-3 years');
  await choose(panel, 'All conditions', 'Any condition');
  await expect.poll(() => current(page)).toBe(JSON.stringify(['OR', parts]));
});

test('keeps an invalid API value out of the date input', async ({ page }) => {
  const panel = await open(
    page,
    `?${new URLSearchParams({ custom_field_query: '["AND",[[4,"gte",{"typed":12}]]]' })}`,
  );
  const raw = panel.getByRole('textbox', { name: 'Custom fields' });
  await expect(raw).toHaveValue(/"typed":12/);
  await raw.fill('["AND",[[4,"gte","today"]]]');
  await expect.poll(() => current(page)).toBe('["AND",[[4,"gte","today"]]]');
});

test('goes back once after typing a text filter', async ({ page }) => {
  const panel = await open(page);
  await choose(panel, 'Choose a field', 'Contract number');
  await choose(panel, 'Has the field', 'Contains text');
  await panel.getByRole('textbox', { name: 'Contract number' }).pressSequentially('house');
  await expect.poll(() => current(page)).toBe('["OR",[[1,"icontains","house"]]]');
  await page.keyboard.press('Escape');
  await page.goBack();
  await expect.poll(() => current(page)).toBe('["OR",[[1,"exists",true]]]');
});

test('hides the builder and does not ask for field names without permission', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  let calls = 0;
  page.on('request', (request) => {
    if (new URL(request.url()).pathname.endsWith('/api/custom_fields/')) calls++;
  });
  await page.setViewportSize({ width: 1550, height: 950 });
  await page.goto('documents');
  const bar = page.getByRole('region', { name: 'Filters' });
  await expect(bar.getByRole('button', { name: /^Dates/ })).toBeVisible();
  await expect(button(bar, 'Custom fields')).toHaveCount(0);
  expect(calls).toBe(0);
});

test('allows four levels and preserves a negated group when adding a neighbor', async ({ page }) => {
  const initial = '["NOT",["OR",[[5,"exact",true]]]]';
  const panel = await open(page, `?${new URLSearchParams({ custom_field_query: initial })}`);
  const add = button(panel, 'Add a group');
  await add.last().click();
  await choose(panel, 'Choose a field', 'Amount');
  await expect.poll(() => current(page)).toBe(`["OR",[${initial},["OR",[[8,"exists",true]]]]]`);
  await panel
    .getByRole('button', { name: /Any condition/ })
    .last()
    .click();
  await expect(page.getByRole('option', { name: 'Not', exact: true })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await add.first().click();
  await expect(add.first()).toBeDisabled();
  await expect(add.nth(2)).toBeDisabled();
});

test('keeps four levels in reach on a narrow screen', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  const query = '["OR",[["AND",[["NOT",["OR",[[4,"gte","30 days ago"]]]]]]]]';
  await page.goto(`documents?${new URLSearchParams({ custom_field_query: query })}`);
  const bar = page.getByRole('region', { name: 'Filters' });
  await bar.getByRole('button', { name: /^Filters/ }).click();
  await button(bar, 'Custom fields').click();
  const panel = menu(page);
  const number = panel.getByRole('textbox', { name: 'Number' });
  await expect(number).toHaveValue('30');
  await number.fill('20');
  await expect.poll(() => current(page)).toBe(query.replace('30', '20'));
  expect(await panel.evaluate((node) => node.scrollWidth - node.clientWidth)).toBe(0);
  await button(panel, 'Remove condition').click();
  await expect.poll(() => current(page)).toBeNull();
});

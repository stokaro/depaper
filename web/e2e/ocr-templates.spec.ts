import type { Page } from '@playwright/test';
import { asUser, expect, ownArchive, test } from './test.ts';

test('a keyboard user can add a zone, adjust it, save it and edit it again', async ({ page }) => {
  await ownArchive(page);
  await page.goto('ocr-templates');
  await page.getByRole('button', { name: 'New OCR template' }).click();
  const editor = page.getByRole('dialog', { name: /OCR template/ });
  await expect(editor.getByRole('button', { name: 'Save', exact: true })).toBeDisabled();
  await editor.getByRole('textbox', { name: 'Name', exact: true }).fill('Marlowe');
  await editor.getByRole('tab', { name: 'Zones', exact: true }).click();
  await editor.getByRole('button', { name: 'Add zone' }).press('Enter');
  const box = editor.getByRole('button', { name: /Move zone/ });
  await box.press('ArrowRight');
  await editor.getByRole('spinbutton', { name: 'Width' }).fill('37');
  await editor.getByRole('textbox', { name: 'Zone name' }).fill('Invoice');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editor).toBeHidden();
  await page.getByRole('button', { name: 'Marlowe', exact: true }).click();
  await editor.getByRole('tab', { name: 'Zones', exact: true }).click();
  await expect(editor.getByRole('textbox', { name: 'Zone name' })).toHaveValue('Invoice');
  await expect(editor.getByRole('spinbutton', { name: 'Width' })).toHaveValue('37');
});

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const start = async (page: Page) => {
  await ownArchive(page);
  await page.goto('ocr-templates');
  await button(page, 'New OCR template').click();
  await page.getByRole('textbox', { name: 'Name', exact: true }).fill('Marlowe');
};
const chooseSample = async (page: Page) => {
  await page.getByRole('combobox', { name: 'Sample document' }).fill('water bill');
  const option = page.getByRole('option', { name: /Annual water bill.+\d{4}-\d\d-\d\d/ }).first();
  await option.click();
  await expect(page.getByRole('img', { name: /Page/ })).toBeVisible();
};
const draw = async (page: Page, abort = false) => {
  const image = page.getByRole('img', { name: /Page/ });
  await page.getByRole('region', { name: 'Page with zones' }).evaluate((node) => node.scrollTo(0, 0));
  const box = await image.boundingBox();
  if (!box) throw Error('Missing sample');
  await page.mouse.move(box.x + box.width * 0.08, box.y + box.height * 0.05);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.32, box.y + box.height * 0.14, { steps: 5 });
  if (abort) await page.keyboard.press('Escape');
  await page.mouse.up();
};
test('drawing, testing and opening a zone again use the saved image and version', async ({ page }) => {
  await start(page);
  const writes: string[] = [];
  page.on('request', (req) => {
    if (req.method() !== 'GET' && req.url().includes('/api/documents/')) writes.push(req.method());
  });
  const preview = page.waitForRequest(/document-page-image/);
  await chooseSample(page);
  await draw(page, true);
  await expect(page.getByRole('button', { name: /Move zone/ })).toHaveCount(0);
  await draw(page);
  const name = page.getByRole('textbox', { name: 'Zone name' });
  await name.fill('Invoice');
  await page.getByRole('button', { name: /^Trim spaces/ }).click();
  await page.getByRole('option', { name: 'Numeric', exact: true }).click();
  await page.getByRole('textbox', { name: 'Validation pattern' }).fill('^\\d{4}$');
  const request = page.waitForRequest(/test-zone/);
  await button(page, 'Test zone').click();
  await expect(page.getByText('Invoice 48213', { exact: true })).toBeVisible();
  await expect(page.getByText('48213', { exact: true })).toBeVisible();
  await expect(page.getByText('Does not match the pattern')).toBeInViewport({ ratio: 1 });
  await expect(page.getByText('Invoice 48213', { exact: true })).toBeInViewport({ ratio: 1 });
  const sent = await request;
  const version = new URL((await preview).url()).searchParams.get('version');
  expect(version).toBeTruthy();
  expect(new URL(sent.url()).searchParams.get('version')).toBe(version);
  expect(sent.postDataJSON().zone).toMatchObject({
    name: 'Invoice',
    transform: 'numeric',
    zone_source_width: 800,
    zone_source_height: 1000,
  });
  expect(writes).toEqual([]);
  const width = page.getByRole('spinbutton', { name: 'Width' });
  const pixels = await width.inputValue();
  await width.fill('231');
  await expect(page.getByText('Invoice 48213')).toBeHidden();
  await width.fill(pixels);
  await button(page, 'Save').click();
  await button(page, 'Marlowe').click();
  await expect(page.getByRole('img', { name: /Page/ })).toBeVisible();
  await page.getByRole('tab', { name: 'Zones', exact: true }).click();
  await expect(width).toHaveValue(pixels);
  await expect(name).toHaveValue('Invoice');
});
test('move and resize a drawn zone and cancel a change with Escape', async ({ page }) => {
  await start(page);
  await chooseSample(page);
  await draw(page);
  const zone = page.getByRole('button', { name: /Move zone/ });
  const drag = async (resize: boolean, abort = false) => {
    const target = resize ? zone.locator('[data-handle="se"]') : zone;
    const rect = await target.boundingBox();
    if (!rect) throw Error('Missing zone or handle');
    const x = rect.x + rect.width / 2;
    const y = rect.y + rect.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 24, y + 16, { steps: 4 });
    if (abort) await page.keyboard.press('Escape');
    await page.mouse.up();
  };
  const value = async (name: string) =>
    Number(await page.getByRole('spinbutton', { name, exact: true }).inputValue());
  const x = await value('Left');
  const w = await value('Width');
  await drag(false);
  const moved = await value('Left');
  expect(moved).toBeGreaterThan(x);
  expect(await value('Width')).toBe(w);
  await drag(true, true);
  expect(await value('Width')).toBe(w);
  await drag(true);
  expect(await value('Width')).toBeGreaterThan(w);
  expect(await value('Left')).toBe(moved);
});

test('zoom does not change coordinates and each page lists its own zones', async ({ page }) => {
  await start(page);
  await chooseSample(page);
  const rect = async () =>
    Promise.all(
      ['Left', 'Top', 'Width', 'Height'].map((name) =>
        page.getByRole('spinbutton', { name, exact: true }).inputValue().then(Number),
      ),
    );
  await draw(page);
  const initial = await rect();
  await button(page, 'Remove zone').click();
  for (let i = 0; i < 4; i++) await button(page, 'Zoom in').click();
  await draw(page);
  const zoomed = await rect();
  for (const [index, value] of initial.entries())
    expect(Math.abs(value - (zoomed[index] ?? 0))).toBeLessThanOrEqual(2);
  await page.getByRole('button', { name: /Reset to 100/ }).click();
  await button(page, 'Next page').click();
  await expect(page.getByRole('img', { name: /Page\D*2/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Move zone/ })).toHaveCount(0);
  await draw(page);
  await button(page, 'Add zone').click();
  await page.getByRole('checkbox', { name: 'Last page' }).press('Space');
  await expect(page.getByRole('spinbutton', { name: 'Page' })).toHaveCount(0);
  await expect(button(page, 'Save')).toBeEnabled();
  const submitted = page.waitForRequest(
    (req) => req.url().endsWith('/api/ocr_templates/') && req.method() === 'POST',
  );
  await button(page, 'Save').click();
  await expect(button(page, 'Marlowe')).toBeVisible();
  expect((await submitted).postDataJSON().zones.map((one: { page: number }) => one.page)).toEqual([1, 2, -1]);
});
test('a new custom field is selected and closing a changed template asks first', async ({ page }) => {
  await start(page);
  await page.getByRole('tab', { name: 'Zones', exact: true }).click();
  await button(page, 'Add zone').click();
  await button(page, 'New custom field').click();
  const nested = page.getByRole('dialog', { name: 'New custom field' });
  await nested.getByRole('textbox', { name: 'Name', exact: true }).fill('Marlowe reference');
  await nested.getByRole('button', { name: 'Create' }).click();
  await expect(page.getByRole('button', { name: /Marlowe reference/ })).toBeVisible();
  await page.keyboard.press('Escape');
  const question = page.getByRole('alertdialog', { name: 'Leave without saving?' });
  await question.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByRole('button', { name: /Marlowe reference/ })).toBeVisible();
  await button(page, 'Save').click();
  await expect(button(page, 'Marlowe')).toBeVisible();
  const response = await page.request.get('api/ocr_templates/');
  expect((await response.json()).results[0].zones[0]).toMatchObject({
    target: 'custom_field',
    custom_field: expect.any(Number),
  });
});
test('a user with read access only has no actions', async ({ page }) => {
  await ownArchive(page);
  await page.request.post('api/ocr_templates/', { data: { name: 'Marlowe' } });
  await asUser(page, { permissions: ['view_uisettings', 'view_ocrtemplate'] });
  await page.goto('ocr-templates');
  await expect(page.getByText('Marlowe')).toBeVisible();
  await expect(button(page, 'New OCR template')).toHaveCount(0);
  await expect(button(page, 'Marlowe')).toHaveCount(0);
  await expect(page.getByRole('row', { name: /Marlowe/ }).getByRole('button')).toHaveCount(0);
  await expect(page.getByRole('checkbox')).toHaveCount(0);
});

test('use the latest permissions except for changes in the editor', async ({ page }) => {
  const permissions = { default_owner: 2, default_view_users: [3], default_edit_groups: [1] };
  const settings = await asUser(page, { is_superuser: true, settings: { permissions } });
  await start(page);
  await page.getByRole('button', { name: /Empty the field.*Owner/ }).click();
  settings.settings = { permissions: { ...permissions, default_owner: 1, default_view_users: [2] } };
  const sent = page.waitForRequest(
    (req) => req.url().endsWith('/api/ocr_templates/') && req.method() === 'POST',
  );
  await button(page, 'Save').click();
  expect((await sent).postDataJSON()).toMatchObject({
    owner: null,
    set_permissions: { view: { users: [2] }, change: { groups: [1] } },
  });
});

test('accept a two-digit width and a negative order typed one key at a time', async ({ page }) => {
  await start(page);
  await page.getByRole('tab', { name: 'Zones', exact: true }).click();
  await button(page, 'Add zone').click();
  for (const [name, value] of [
    ['Width', '15'],
    ['Order', '-4'],
  ] as const) {
    const input = page.getByRole('spinbutton', { name, exact: true });
    await input.focus();
    await input.press('ControlOrMeta+a');
    await input.pressSequentially(value);
    await input.press('Tab');
    await expect(input).toHaveValue(value, { timeout: 1500 });
  }
  await button(page, 'Save').click();
  await expect(button(page, 'Marlowe')).toBeVisible();
  const saved = await page.request.get('api/ocr_templates/');
  expect((await saved.json()).results[0].zones[0]).toMatchObject({ width: 15, order: -4 });
});
async function openSaved(page: Page, changes: Record<string, unknown> = {}, sample: number | null = 101) {
  await ownArchive(page);
  const data = {
    name: 'House bills',
    owner: 1,
    source_width: 1600,
    source_height: 2000,
    sample_document: sample,
    zones: [
      {
        name: 'Reference',
        x: 45,
        y: 69,
        width: 2,
        height: 37,
        page: 1,
        order: 0,
        target: 'title',
        custom_field: null,
        transform: 'strip',
        ocr_language: 'eng',
        date_format: '',
        validation_regex: '',
        zone_source_width: null,
        zone_source_height: null,
        ...changes,
      },
    ],
  };
  expect((await page.request.post('api/ocr_templates/', { data })).ok()).toBe(true);
  await page.goto('ocr-templates');
  await button(page, 'House bills').click();
}
test('rename a template after deleting its custom field without replacing its zones', async ({ page }) => {
  await openSaved(page, { target: 'custom_field' }, null);
  await page.getByRole('textbox', { name: 'Name', exact: true }).fill('Marlowe');
  await expect(button(page, 'Save')).toBeEnabled({ timeout: 1500 });
  const patch = page.waitForRequest(
    (req) => req.method() === 'PATCH' && req.url().includes('/api/ocr_templates/'),
  );
  await button(page, 'Save').click();
  expect((await patch).postDataJSON()).toEqual({ name: 'Marlowe' });
});
test('test untouched rectangles without rounding their original coordinates', async ({ page }) => {
  await openSaved(page);
  await page.getByRole('tab', { name: 'Zones', exact: true }).click();
  const sent = page.waitForRequest(/test-zone/);
  await button(page, 'Test zone').click();
  expect((await sent).postDataJSON().zone).toMatchObject({
    width: 2,
    height: 37,
    x: 45,
    y: 69,
    zone_source_width: 1600,
    zone_source_height: 2000,
  });
});
test('retain an unfinished sample choice and ask before discarding it', async ({ page }) => {
  await start(page);
  const input = page.getByRole('combobox', { name: 'Sample document' });
  await input.fill('Nothing by this name');
  await input.press('Tab');
  await expect(button(page, 'Save')).toBeDisabled({ timeout: 1500 });
  await button(page, 'Cancel').click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click();
  await expect(input).toHaveValue('Nothing by this name');
});
test('clear an unavailable sample and keep its zones', async ({ page, expectedMessages }) => {
  expectedMessages.push(/404.*documents\/9999999/);
  await openSaved(page, {}, 9999999);
  await expect(page.getByText(/This document is unavailable/)).toBeVisible();
  const clear = page.getByRole('button', { name: /Empty the field.*Sample document/ });
  await expect(clear).toBeVisible({ timeout: 1500 });
  await clear.click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Remove' }).click();
  const patch = page.waitForRequest(
    (req) => req.method() === 'PATCH' && req.url().includes('/api/ocr_templates/'),
  );
  await button(page, 'Save').click();
  expect((await patch).postDataJSON()).toEqual({ sample_document: null });
});

test('distinguish the names before a delete', async ({ page }) => {
  await ownArchive(page);
  for (const owner of [1, 2])
    await page.request.post('api/ocr_templates/', { data: { name: 'Marlowe', owner } });
  await page.goto('ocr-templates');
  await expect(button(page, 'Marlowe · #1')).toBeVisible({ timeout: 3000 });
  await page.getByRole('button', { name: /Delete.*Marlowe · #2/ }).click();
  const prompt = page.getByRole('alertdialog');
  await expect(prompt).toContainText('Marlowe · #2');
  const sent = page.waitForRequest((req) => req.method() === 'DELETE');
  await prompt.getByRole('button', { name: 'Delete', exact: true }).click();
  expect((await sent).url()).toMatch(/ocr_templates\/2\/$/);
  await expect(button(page, 'Marlowe')).toBeVisible();
});
test.describe('a narrow touch screen', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test('pan across an enlarged sample, then return to drawing', async ({ page }) => {
    await start(page);
    await chooseSample(page);
    for (let i = 0; i < 5; i++) await button(page, 'Zoom in').tap();
    const pan = button(page, 'Pan page');
    await expect(pan).toBeVisible({ timeout: 1800 });
    await pan.tap();
    const image = page.getByRole('img', { name: /Page/ });
    await expect(image.locator('..')).toHaveCSS('touch-action', 'auto');
    const view = page.getByRole('region', { name: 'Page with zones' });
    await view.evaluate((node) => node.scrollTo(node.scrollWidth, node.scrollHeight));
    await pan.tap();
    await expect(image.locator('..')).toHaveCSS('touch-action', 'none');
    await view.scrollIntoViewIfNeeded();
    const box = await view.boundingBox();
    if (!box) throw Error('No viewport');
    await page.mouse.move(box.x + box.width * 0.35, box.y + box.height * 0.65);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.7, box.y + box.height * 0.81, { steps: 4 });
    await page.mouse.up();
    const left = page.getByRole('spinbutton', { name: 'Left' });
    await expect(left).toBeVisible();
    expect(Number(await left.inputValue())).toBeGreaterThan(400);
    expect(Number(await page.getByRole('spinbutton', { name: 'Top' }).inputValue())).toBeGreaterThan(500);
  });
});

test('a concurrent replacement keeps the editor open with its own entries', async ({
  page,
  expectedMessages,
}) => {
  expectedMessages.push(/409/);
  await openSaved(page);
  await page.getByRole('tab', { name: 'Zones', exact: true }).click();
  const name = page.getByRole('textbox', { name: 'Zone name' });
  await name.fill('Bank');
  await page.route('**/api/ocr_templates/1/', async (route) => {
    if (route.request().method() !== 'PATCH') return route.continue();
    return route.fulfill({ status: 409, json: { detail: 'Changed' } });
  });
  const sent = page.waitForRequest(
    (req) => req.method() === 'PATCH' && req.url().includes('/api/ocr_templates/'),
  );
  await button(page, 'Save').click();
  const data = (await sent).postDataJSON();
  expect(data.expected.zones[0].name).toBe('Reference');
  expect(data.zones[0].name).toBe('Bank');
  await expect(button(page, 'Save')).toBeEnabled();
  await expect(name).toHaveValue('Bank');
});

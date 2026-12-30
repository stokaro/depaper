import type { Locator, Page } from '@playwright/test';
import { tooWide } from './rules.ts';
import { asUser, expect, ownUser, sentChanges, test } from './test.ts';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const tab = (page: Page, name: string) =>
  page
    .getByRole('navigation', { name: 'Parts of the configuration' })
    .getByRole('link', { name, exact: true });
const saved = (page: Page) => page.getByRole('status').filter({ hasText: /^Saved\.$/ });
/** One setting, with its field and what stands below it. */
const setting = (page: Page, name: string) => page.locator(`[data-setting="${name}"]`);
const field = (page: Page, name: string) => setting(page, name).getByRole('textbox');
const pick = async (page: Page, name: string, option: string) => {
  await setting(page, name).getByRole('button').first().click();
  await page.getByRole('option', { name: option, exact: true }).click();
};
/** The text without the marks around inserted words. */
const says = async (place: Locator, words: string) =>
  expect
    .poll(async () => ((await place.textContent()) ?? '').replace(/[\u2066-\u2069]/g, ''))
    .toContain(words);
const open = async (page: Page, part = '') => {
  await page.goto(`config${part && `/${part}`}`);
  await expect(page.locator('main form')).toBeVisible();
};
/** What the server has. */
const stored = async (page: Page) => (await page.request.get('api/config/1/')).json();

test.beforeEach(({ context }) => ownUser(context));

test('the first read uses the configuration list', async ({ page }) => {
  const reads: string[] = [];
  page.on('request', (request) => {
    const path = new URL(request.url()).pathname;
    if (path.includes('/api/config/') && request.method() === 'GET') reads.push(path);
  });
  await open(page);
  expect(reads[0]).toMatch(/\/api\/config\/$/);
});

test('the form waits for the save before accepting more edits', async ({ page }) => {
  await open(page);
  const title = field(page, 'app_title');
  await title.fill('Mine');
  let release = () => {};
  const wait = new Promise<void>((done) => {
    release = done;
  });
  await page.route('**/api/config/**', async (route) => {
    if (route.request().method() === 'GET') await wait;
    await route.continue();
  });
  try {
    await button(page, 'Save').click();
    await expect(page.locator('main form')).toHaveAttribute('inert', '');
  } finally {
    release();
  }
  await expect(saved(page)).toBeVisible();
  await title.fill('Another title');
  await expect(button(page, 'Save')).toBeEnabled();
});

test('blank input keeps a stored key and a padded mask cannot be saved', async ({ page }) => {
  await open(page, 'ai');
  const key = setting(page, 'llm_api_key').locator('input');
  await key.fill('synthetic-key');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await key.fill('   ');
  await expect(button(page, 'Save')).toBeDisabled();
  await key.fill(' *** ');
  await says(setting(page, 'llm_api_key'), 'A key needs something else than asterisks.');
  await expect(button(page, 'Save')).toBeDisabled();
  await key.fill('');
  const changes = sentChanges(page);
  await field(page, 'llm_model').fill('small');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(changes).toEqual([{ llm_model: 'small' }]);
});

test('a title counts at once, in the bar and in the window', async ({ page }) => {
  await open(page);
  await says(setting(page, 'app_title'), 'Now: Depaper, the default.');
  await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
  await field(page, 'app_title').fill('Our papers');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await expect(page.getByRole('banner').getByText('Our papers', { exact: true })).toBeVisible();
  await expect(page).toHaveTitle(/Our papers/);
  await says(setting(page, 'app_title'), 'Now: Our papers, saved here.');
});

test('a value from outside counts until another one is saved, and again after a reset', async ({ page }) => {
  await open(page, 'ocr');
  const language = setting(page, 'language');
  await says(language, 'Now: deu+eng, from PAPERLESS_OCR_LANGUAGE.');
  await expect(field(page, 'language')).toHaveValue('');
  await expect(field(page, 'language')).toHaveAccessibleDescription(/PAPERLESS_OCR_LANGUAGE/);
  await field(page, 'language').fill('fra');
  await button(page, 'Save').click();
  await says(language, 'Now: fra, saved here.');
  await says(language, 'PAPERLESS_OCR_LANGUAGE is set too. The value here wins.');

  await language.getByRole('button', { name: /^Do not set here/ }).click();
  await expect(field(page, 'language')).toBeFocused();
  await button(page, 'Save').click();
  await says(language, 'Now: deu+eng, from PAPERLESS_OCR_LANGUAGE.');
  expect((await stored(page)).language).toBeNull();
});

test('options name the variable they override and distinguish page numbers from counts', async ({ page }) => {
  await open(page, 'ocr');
  await field(page, 'user_args').fill('{"language":"ita","pages":"3"}');
  await button(page, 'Save').click();
  await says(setting(page, 'language'), 'Now: ita');
  await says(setting(page, 'language'), 'PAPERLESS_OCR_LANGUAGE is also set');
  await says(setting(page, 'pages'), 'Now: page selection 3.');
});

test('the logo and every OCR variable link to their documentation', async ({ page }) => {
  await open(page, 'general');
  await expect(page.getByRole('link', { name: 'PAPERLESS_APP_LOGO' })).toHaveAttribute(
    'href',
    /settings\.md#title-and-logo$/,
  );
  await open(page, 'ocr');
  await expect(setting(page, 'language').getByRole('link')).toHaveAttribute(
    'href',
    /settings\.md#text-recognition$/,
  );
  await expect(setting(page, 'remote_ocr_mode').getByRole('link')).toHaveAttribute(
    'href',
    /settings\.md#external-ocr$/,
  );
});

test('a wrong value from outside does not count, and the page says so', async ({ page }) => {
  await open(page, 'ocr');
  await says(setting(page, 'image_dpi'), 'Now: nothing, the default.');
  await says(setting(page, 'image_dpi'), 'PAPERLESS_OCR_IMAGE_DPI is set to a wrong value');
});

test('"off" is a value, and not the same as "not set"', async ({ page }) => {
  await open(page, 'ocr');
  await says(setting(page, 'deskew'), 'Now: On, the default.');
  await pick(page, 'deskew', 'Off');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await page.reload();
  await expect(setting(page, 'deskew').getByRole('button').first()).toContainText('Off');
  await says(setting(page, 'deskew'), 'Now: Off, saved here.');
  expect((await stored(page)).deskew).toBe(false);
  await pick(page, 'deskew', 'Not set here');
  await button(page, 'Save').click();
  await says(setting(page, 'deskew'), 'Now: On, the default.');
  expect((await stored(page)).deskew).toBeNull();
});

test('wrong JSON cannot be saved, also from another part of the page', async ({ page }) => {
  await open(page, 'ocr');
  await field(page, 'user_args').fill('{bad');
  await says(setting(page, 'user_args'), 'This is not JSON.');
  await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
  await tab(page, 'General').click();
  await expect(page.getByText('Complete these fields first, then you can save:')).toBeVisible();
  await button(page, 'Show the field').click();
  await expect(page).toHaveURL(/\/config\/ocr$/);
  await expect(field(page, 'user_args')).toBeFocused();
  await field(page, 'user_args').fill('{"language": "ita"}');
  await button(page, 'Save').click();
  await says(setting(page, 'user_args'), 'The options here count.');
  await says(setting(page, 'language'), 'Now: ita. An entry in “Options as JSON” decides this');
});

test('one save sends the changes of all parts, and nothing else', async ({ page }) => {
  const changes = sentChanges(page);
  await open(page);
  await field(page, 'app_title').fill('Papers');
  await tab(page, 'Text recognition').click();
  await field(page, 'pages').fill('3');
  await tab(page, 'Barcodes').click();
  await pick(page, 'barcodes_enabled', 'On');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(changes).toEqual([{ app_title: 'Papers', pages: 3, barcodes_enabled: true }]);
});

test('Cancel brings the saved values back, and nobody leaves without a question', async ({ page }) => {
  await open(page);
  await field(page, 'app_title').fill('Papers');
  await page
    .getByRole('navigation', { name: 'Main navigation' })
    .getByRole('link', { name: 'Tasks' })
    .click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Stay here' }).click();
  await expect(field(page, 'app_title')).toHaveValue('Papers');
  await button(page, 'Cancel').click();
  await expect(field(page, 'app_title')).toHaveValue('');
  await page
    .getByRole('navigation', { name: 'Main navigation' })
    .getByRole('link', { name: 'Tasks' })
    .click();
  await expect(page).toHaveURL(/\/tasks$/);
});

test('a key is never in the page again, and stays when something else is saved', async ({ page }) => {
  await open(page, 'ai');
  const key = setting(page, 'llm_api_key').locator('input');
  await key.fill('s3cret-value');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await page.reload();
  await says(setting(page, 'llm_api_key'), 'A key is saved, and nobody can read it again.');
  await says(setting(page, 'llm_api_key'), 'Hidden value saved here.');
  await expect(setting(page, 'llm_api_key')).not.toContainText('nothing');
  await expect(key).toHaveValue('');
  await expect(key).toHaveAttribute('placeholder', /^•+$/);
  // The field is empty for a new key, and an empty one changes nothing.
  await key.focus();
  await expect(key).toHaveValue('');
  await field(page, 'llm_model').focus();
  await expect(key).toHaveValue('');
  await expect(key).toHaveAttribute('placeholder', /^•+$/);
  await expect(button(page, 'Save')).toHaveAttribute('aria-disabled', 'true');
  expect(await page.content()).not.toContain('s3cret-value');

  const changes = sentChanges(page);
  await field(page, 'llm_model').fill('small');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(changes).toEqual([{ llm_model: 'small' }]);
  await setting(page, 'llm_api_key').getByRole('button').click();
  await says(setting(page, 'llm_api_key'), 'The saved key goes away when you save.');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect((await stored(page)).llm_api_key).toBeNull();
});

test.describe('the reason of the server', () => {
  test.use({ expectedMessages: [/400/] });

  test('stands at its field, and the page leads there', async ({ page }) => {
    await open(page, 'ocr');
    await field(page, 'language').fill('Deutsch!');
    await tab(page, 'AI').click();
    await button(page, 'Save').click();
    await expect(page.getByRole('alert')).toContainText('The server does not take these fields:');
    await button(page, 'Show the field').click();
    await expect(field(page, 'language')).toBeFocused();
    await says(setting(page, 'language'), 'Tesseract has no such language.');
    await expect(button(page, 'Save')).toBeDisabled();
    await field(page, 'language').fill('deu');
    await expect(button(page, 'Save')).toBeEnabled();
    await expect(page.getByText('Tesseract has no such language.')).toHaveCount(0);
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
  });

  test('a late answer for the logo leaves a newer saved title alone', async ({ page }) => {
    await open(page);
    const title = field(page, 'app_title');
    await title.fill('New title');
    let release = () => {};
    const wait = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/config/**', async (route) => {
      if (!route.request().headers()['content-type']?.includes('multipart/form-data'))
        return route.continue();
      const response = await route.fetch();
      await wait;
      await route.fulfill({ response });
    });
    try {
      const chooser = page.waitForEvent('filechooser');
      await button(page, 'Choose a logo').click();
      await (await chooser).setFiles({ name: 'new.png', mimeType: 'image/png', buffer: Buffer.from('x') });
      await expect.poll(async () => (await stored(page)).app_logo).not.toBeNull();
      await tab(page, 'Text recognition').click();
      await tab(page, 'General').click();
      await expect(page.getByRole('region', { name: 'Logo' }).getByRole('button').first()).toBeDisabled({
        timeout: 2000,
      });
      await button(page, 'Save').click();
      await expect(saved(page)).toBeVisible();
    } finally {
      release();
    }
    await expect(page.getByText('The logo is saved.')).toBeVisible();
    await expect(title).toHaveValue('New title');
    expect((await stored(page)).app_title).toBe('New title');
  });

  test('a fresh read after a local removal finds a logo saved elsewhere', async ({ page }) => {
    await open(page);
    const chooser = page.waitForEvent('filechooser');
    await button(page, 'Choose a logo').click();
    const file = { name: 'other.png', mimeType: 'image/png', buffer: Buffer.from('x') };
    await (await chooser).setFiles(file);
    await button(page, 'Remove the logo').click();
    await expect(page.getByText('The logo is removed.')).toBeVisible();
    expect((await page.request.patch('api/config/1/', { multipart: { app_logo: file } })).ok()).toBe(true);
    await field(page, 'app_title').fill('Revised title');
    await button(page, 'Save').click();
    await expect(saved(page)).toBeVisible();
    await expect(button(page, 'Remove the logo')).toBeVisible({ timeout: 3000 });
  });

  test('about a file that is no logo leaves the old one', async ({ page }) => {
    await open(page);
    const logo = page.getByRole('region', { name: 'Logo' });
    const choose = async (name: string, mimeType: string) => {
      const chooser = page.waitForEvent('filechooser');
      await logo.getByRole('button', { name: 'Choose a logo' }).click();
      await (await chooser).setFiles({ name, mimeType, buffer: Buffer.from('x') });
    };
    await expect(logo.getByText('There is no logo.')).toBeVisible();
    await field(page, 'app_title').fill('Not saved yet');
    await choose('a.png', 'image/png');
    await expect(logo.getByText('The logo is saved.')).toBeVisible();
    await expect(logo.getByRole('img', { name: 'The present logo' })).toBeVisible();
    await expect(page.getByRole('banner').locator('img')).toBeVisible();
    // It goes to the server alone, and the other entries wait for "Save".
    await expect(field(page, 'app_title')).toHaveValue('Not saved yet');
    expect((await stored(page)).app_title).toBeNull();

    await choose('a.txt', 'text/plain');
    await expect(logo.getByRole('alert')).toContainText('Depaper knows only JPEG, PNG, GIF and SVG files.');
    await expect(logo.getByRole('img')).toBeVisible();

    await logo.getByRole('button', { name: 'Remove the logo' }).click();
    await expect(logo.getByText('The logo is removed.')).toBeVisible();
    await expect(logo.getByRole('img')).toHaveCount(0);
    await expect(logo.getByRole('button', { name: 'Choose a logo' })).toBeFocused();
    expect((await stored(page)).app_logo).toBeNull();
  });
});

test('a setting that somebody else has changed meanwhile needs a decision', async ({ page }) => {
  await open(page);
  await field(page, 'app_title').fill('Mine');
  await page.request.patch('api/config/1/', { data: { app_title: 'Theirs', pages: 2 } });
  await button(page, 'Save').click();
  const question = page.getByRole('alert');
  await says(question, 'Appearance: Title: Theirs');
  await question.getByRole('button', { name: 'Keep my entry' }).click();
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  expect(await stored(page)).toMatchObject({ app_title: 'Mine', pages: 2 });
});

test('a saved service still needs approval on the server', async ({ page }) => {
  await open(page, 'ocr');
  await pick(page, 'remote_ocr_engine', 'Azure AI');
  await field(page, 'remote_ocr_endpoint').fill('https://ocr.example.org/office/');
  await field(page, 'remote_ocr_api_key').fill('invented-service-key');
  await button(page, 'Save').click();
  await expect(saved(page)).toBeVisible();
  await expect(page.getByText(/DEPAPER_REMOTE_OCR_APPROVAL/)).toBeVisible();
  await says(setting(page, 'remote_ocr_api_key'), 'Hidden value saved here.');
  await expect(setting(page, 'remote_ocr_api_key')).not.toContainText('nothing');
  await expect(page.getByText(/External recognition is off/)).toHaveCount(0);
});

test('functions that do not exist yet say so, with their tasks', async ({ page }) => {
  await open(page, 'barcodes');
  for (const name of [
    'Search for barcodes',
    'Contents of barcodes',
    'Tags',
    'Archive serial number',
    'Separate documents in a stack',
  ]) {
    const active = page.getByRole('region', { name, exact: true });
    await expect(active).toBeVisible();
    await expect(active.getByText('Depaper does not have this function yet.')).toHaveCount(0);
  }
  const group = page.getByRole('region', { name: 'Separate documents in a stack' });
  await expect(group.getByText(/PAPERLESS_CONSUMER_ENABLE_BARCODES/).first()).toBeVisible();
  await expect(group.getByText(/PATCHT/).first()).toBeVisible();
  await tab(page, 'Text recognition').click();
  await expect(field(page, 'user_args')).toHaveAccessibleDescription(/explicit pixel limit/);
  await expect(page.getByText(/Azure receives the entire file/)).toBeVisible();
  await expect(page.getByText(/External recognition is off/)).toBeVisible();
  await tab(page, 'AI').click();
  const language = page.getByRole('region', { name: 'Language model', exact: true });
  await expect(language.getByText('Depaper does not have this function yet.')).toHaveCount(0);
  await expect(language.getByText(/DEPAPER_AI_LLM_APPROVAL/)).toBeVisible();
  await expect(language.getByText(/up to five similar documents/)).toBeVisible();
  const index = page.getByRole('region', { name: 'Search by meaning', exact: true });
  await expect(index.getByText('Depaper does not have this function yet.')).toHaveCount(0);
  await expect(index.getByText(/DEPAPER_AI_EMBEDDING_APPROVAL/)).toBeVisible();
  await expect(index.getByText(/notes and custom fields/)).toBeVisible();
  await expect(index.getByText(/document count/)).toBeVisible();
  await says(setting(page, 'llm_embedding_endpoint'), 'The server uses a hidden value from');
  await expect(index).not.toContainText('models.invalid');
  await says(setting(page, 'llm_embedding_api_key'), 'Now: nothing, the default.');
  await says(setting(page, 'llm_embedding_chunk_size'), '1,024');
});

test('without the right to change, everything is readable and nothing can be saved', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_applicationconfiguration'] });
  await open(page, 'ocr');
  await expect(page.getByText(/change_applicationconfiguration/)).toBeVisible();
  await says(setting(page, 'language'), 'Now: deu+eng');
  await expect(field(page, 'language')).toHaveAttribute('readonly', '');
  await expect(button(page, 'Save')).toHaveCount(0);
  await tab(page, 'General').click();
  await expect(page.getByRole('button', { name: 'Choose a logo' })).toHaveCount(0);
});

test('without the right to read, the dashboard opens with a message', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'change_applicationconfiguration'] });
  await page.goto('config');
  await expect(page).toHaveURL(/\/dashboard$/);
  await expect(page.getByText(/You do not have the right to open this page/)).toBeVisible();
});

test('all parts fit into a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const part of ['general', 'ocr', 'barcodes', 'ai']) {
    await open(page, part);
    const current = page
      .getByRole('navigation', { name: 'Parts of the configuration' })
      .locator('a[aria-current="page"]');
    await expect(current).toBeInViewport({ ratio: 1 });
    expect(await tooWide(page), part).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth), part).toBeLessThanOrEqual(390);
  }
});

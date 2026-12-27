import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, test } from './test.ts';

type CustomField = components['schemas']['CustomField'];

const address = 'attributes/customfields';
const button = (place: Locator | Page, name: string | RegExp) =>
  place.getByRole('button', { name, exact: typeof name === 'string' });
const dialog = (page: Page) => page.getByRole('dialog', { name: /custom field$/ });
const named = (place: Locator | Page) => place.getByRole('textbox', { name: 'Name', exact: true });
const choice = (page: Page, number: number) =>
  dialog(page).getByRole('textbox', { name: new RegExp(`^Choice \\W*${number}\\W*$`) });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^${name}\\b`) });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const question = (page: Page, name: string) => page.getByRole('alertdialog', { name });

const stored = async (page: Page, id: number): Promise<CustomField> =>
  (await page.request.get(`api/custom_fields/${id}/`)).json();
const labels = async (page: Page, id: number) =>
  (await stored(page, id)).extra_data?.select_options?.map(({ label }) => label);

/** A selection with these choices. The ID of a choice is its name in small letters. */
async function selection(page: Page, name: string, names: string[]): Promise<number> {
  const select_options = names.map((label) => ({ id: label.toLowerCase(), label }));
  const answer = await page.request.post('api/custom_fields/', {
    data: { name, data_type: 'select', extra_data: { select_options } },
  });
  expect(answer.status()).toBe(201);
  return (await answer.json()).id;
}
const setChoices = (page: Page, id: number, choices: [id: string, label: string][]) =>
  page.request.patch(`api/custom_fields/${id}/`, {
    data: { extra_data: { select_options: choices.map(([id, label]) => ({ id, label })) } },
  });
const give = async (page: Page, document: number, field: number, value: unknown) =>
  expect(
    (
      await page.request.patch(`api/documents/${document}/`, { data: { custom_fields: [{ field, value }] } })
    ).ok(),
  ).toBe(true);
const valuesOf = async (page: Page, document: number) =>
  (await (await page.request.get(`api/documents/${document}/`)).json()).custom_fields;

/** The bodies of the changes that the page sends. */
function changes(page: Page): object[] {
  const sent: object[] = [];
  page.on('request', (request) => {
    if (request.method() === 'PATCH' && request.url().includes('/api/custom_fields/'))
      sent.push(request.postDataJSON());
  });
  return sent;
}

async function edit(page: Page, name: string): Promise<void> {
  await page.goto(address);
  await button(row(page, name), /^Edit/).click();
  await expect(named(dialog(page))).toHaveValue(name);
}
const save = (page: Page) => button(dialog(page), 'Save').click();

test.beforeEach(({ page }) => ownArchive(page));

test.describe('the page', () => {
  test('lists the fields with their type and their documents, and finds one by its name', async ({
    page,
  }) => {
    const id = await selection(page, 'State of payment', ['Open', 'Paid']);
    for (const document of [101, 102]) await give(page, document, id, 'open');
    await page.goto(address);
    await expect(row(page, 'State of payment')).toContainText(/Choice\W*2/);
    await page.getByRole('searchbox', { name: 'Name contains' }).fill('of pay');
    await expect(page).toHaveURL(/\?name=of(?:\+|%20)pay$/);
    // The titles are a row too.
    await expect(page.getByRole('row')).toHaveCount(2);
    await page.getByRole('searchbox', { name: 'Name contains' }).fill('nothing like this');
    await expect(page.getByText(/^No name contains/)).toBeVisible();
  });

  test('opens exactly the documents with a field, also where it is empty', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await give(page, 101, id, 'open');
    await give(page, 102, id, null);
    await page.goto(address);
    await row(page, 'State')
      .getByRole('link', { name: /2\W* documents/ })
      .click();
    await expect(page).toHaveURL(/\/documents\?custom_field_query=/);
    await expect(page.locator('[data-document]')).toHaveCount(2);
    for (const document of [101, 102])
      await expect(page.locator(`[data-document="${document}"]`)).toBeVisible();
  });

  test('has no way to the documents for a field without any, and for a user who may not see them', async ({
    page,
  }) => {
    const id = await selection(page, 'State', ['Open']);
    await page.goto(address);
    await expect(row(page, 'State')).toContainText(/0/);
    await expect(row(page, 'State').getByRole('link')).toHaveCount(0);
    await give(page, 101, id, 'open');
    await asUser(page, { permissions: ['view_uisettings', 'view_customfield'] });
    await page.reload();
    await expect(row(page, 'State')).toContainText(/1/);
    await expect(row(page, 'State').getByRole('link')).toHaveCount(0);
  });

  test('shows only what the user may do', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_customfield'] });
    await page.goto(address);
    await expect(row(page, 'Amount')).toBeVisible();
    await expect(button(page, 'New custom field')).toHaveCount(0);
    await expect(row(page, 'Amount').getByRole('button')).toHaveCount(0);
    await expect(row(page, 'Amount').getByRole('link')).toHaveCount(0);
  });

  test('deletes a field after a question, and the list loses its column', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    for (const document of [101, 102, 103]) await give(page, document, id, 'open');
    await page.goto('documents?id__in=101');
    await page.getByRole('radio', { name: 'Table' }).click();
    await button(page, 'Display').click();
    await page.getByRole('menuitemcheckbox', { name: 'State' }).click();
    await page.keyboard.press('Escape');
    const column = page.getByRole('columnheader', { name: 'State' });
    await expect(column).toBeVisible();
    await page.goto(address);
    await button(row(page, 'State'), /^Delete/).click();
    const asked = question(page, 'Delete for good?');
    await expect(asked).toContainText(/“\W*State\W*” goes away, with its values in \W*3\W* documents/);
    await expect(asked).toContainText('Saved views lose its column.');
    await button(asked, 'Cancel').click();
    expect((await stored(page, id)).name).toBe('State');
    await button(row(page, 'State'), /^Delete/).click();
    await button(asked, 'Delete').click();
    await expect(notice(page, /^Deleted: \W*State/)).toBeVisible();
    await expect(row(page, 'State')).toHaveCount(0);
    expect(await valuesOf(page, 101)).toEqual([]);
    await page.getByRole('navigation').getByRole('link', { name: 'Documents', exact: true }).click();
    await expect(page.getByRole('columnheader', { name: 'Title' })).toBeVisible();
    await expect(column).toHaveCount(0);
  });

  test('counts the documents again before it asks about a field', async ({ page }) => {
    const id = await selection(page, 'State', ['Open']);
    await page.goto(address);
    await expect(row(page, 'State')).toContainText(/0/);
    for (const document of [101, 102]) await give(page, document, id, 'open');
    await button(row(page, 'State'), /^Delete/).click();
    await expect(question(page, 'Delete for good?')).toContainText(/with its values in \W*2\W* documents/);
  });

  test('says so when there is no field', async ({ page }) => {
    const { results } = await (await page.request.get('api/custom_fields/')).json();
    for (const { id } of results) await page.request.delete(`api/custom_fields/${id}/`);
    await page.goto(address);
    await expect(page.getByText('There are no custom fields yet.')).toBeVisible();
    await expect(page.getByRole('searchbox', { name: 'Name contains' })).toHaveCount(0);
  });
});

test.describe('a new field', () => {
  test('gets nine choices that are typed in a row, and the ninth is on the second page', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New custom field').click();
    await named(dialog(page)).fill('Room');
    await button(dialog(page), /Type$/).click();
    await page.getByRole('option', { name: 'Choice', exact: true }).click();
    const names = ['One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'];
    await choice(page, 1).fill('One');
    for (const name of names.slice(1)) {
      // Both ways lead to the next one.
      if (name.length % 2) await page.keyboard.press('Enter');
      else await button(dialog(page), 'Add a choice').click();
      await page.keyboard.type(name);
    }
    await expect(choice(page, 9)).toHaveValue('Nine');
    await expect(choice(page, 9)).toBeFocused();
    await expect(choice(page, 8)).toHaveCount(0);
    await expect(dialog(page).getByRole('textbox', { name: 'Page' })).toHaveValue('2');
    // The last Enter only begins one more, and an empty one is no choice.
    await page.keyboard.press('Enter');
    await button(dialog(page), 'Create').click();
    await expect(notice(page, /^Created: \W*Room/)).toBeVisible();
    await expect(row(page, 'Room')).toBeVisible();
    const { results } = await (await page.request.get('api/custom_fields/')).json();
    const { extra_data } = results.find(({ name }: CustomField) => name === 'Room');
    expect(extra_data.select_options.map(({ label }: { label: string }) => label)).toEqual(names);
    expect(new Set(extra_data.select_options.map(({ id }: { id: string }) => id)).size).toBe(9);
  });

  test('is created once, also when two presses come before the page shows the first', async ({ page }) => {
    let created = 0;
    await page.route('**/api/custom_fields/', async (route) => {
      if (route.request().method() === 'POST') created += 1;
      await route.continue();
    });
    await page.goto(address);
    await button(page, 'New custom field').click();
    await named(dialog(page)).fill('Room');
    await dialog(page)
      .locator('form')
      .evaluate((form: HTMLFormElement) => {
        form.requestSubmit();
        form.requestSubmit();
      });
    await expect(notice(page, /^Created: \W*Room/)).toBeVisible();
    await expect(row(page, 'Room')).toBeVisible();
    expect(created).toBe(1);
  });

  test('takes several pasted lines as several choices', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New custom field').click();
    await button(dialog(page), /Type$/).click();
    await page.getByRole('option', { name: 'Choice', exact: true }).click();
    await choice(page, 1).evaluate((input) => {
      const clipboardData = new DataTransfer();
      clipboardData.setData('text/plain', 'Cellar\r\n\n Attic \nGarden');
      // Firefox does not take the data into an event of a script.
      const event = new Event('paste', { bubbles: true, cancelable: true });
      Object.defineProperty(event, 'clipboardData', { value: clipboardData });
      input.dispatchEvent(event);
    });
    for (const [index, name] of ['Cellar', 'Attic', 'Garden'].entries())
      await expect(choice(page, index + 1)).toHaveValue(name);
  });

  test('forgets choices with the same name when it gets another type', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New custom field').click();
    await named(dialog(page)).fill('Room');
    const type = async (name: string) => {
      await button(dialog(page), /Type$/).click();
      await page.getByRole('option', { name, exact: true }).click();
    };
    await type('Choice');
    await choice(page, 1).fill('A');
    await page.keyboard.press('Enter');
    await page.keyboard.type('A');
    await button(dialog(page), 'Create').click();
    await expect(dialog(page)).toContainText('Nothing was saved.');
    await type('Text');
    await expect(dialog(page)).not.toContainText('Nothing was saved.');
    await button(dialog(page), 'Create').click();
    await expect(notice(page, /^Created: \W*Room/)).toBeVisible();
  });

  test('takes Enter of an input method as a part of the word', async ({ page }) => {
    await page.goto(address);
    await button(page, 'New custom field').click();
    await button(dialog(page), /Type$/).click();
    await page.getByRole('option', { name: 'Choice', exact: true }).click();
    await choice(page, 1).fill('未払い');
    const enter = { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true };
    await choice(page, 1).dispatchEvent('keydown', { ...enter, isComposing: true });
    await expect(choice(page, 1)).toBeFocused();
    await expect(choice(page, 2)).toHaveCount(0);
    await choice(page, 1).dispatchEvent('keydown', enter);
    await expect(choice(page, 2)).toBeFocused();
  });

  test('for money takes a currency with three letters, and nothing else', async ({ page }) => {
    const sent: unknown[] = [];
    page.on('request', (request) => {
      if (request.method() === 'POST' && request.url().endsWith('/api/custom_fields/'))
        sent.push(request.postDataJSON());
    });
    await page.goto(address);
    await button(page, 'New custom field').click();
    await named(dialog(page)).fill('Price');
    await button(dialog(page), /Type$/).click();
    await page.getByRole('option', { name: 'Amount of money' }).click();
    const currency = dialog(page).getByRole('textbox', { name: 'Usual currency' });
    await currency.fill('euro');
    await button(dialog(page), 'Create').click();
    await expect(currency).toHaveAccessibleDescription(/three letters/);
    expect(sent).toEqual([]);
    await currency.fill('chf');
    await expect(currency).toHaveValue('CHF');
    await expect(currency).toHaveAccessibleDescription(/Swiss Franc/);
    await button(dialog(page), 'Create').click();
    await expect(notice(page, /^Created: \W*Price/)).toBeVisible();
    expect(sent).toEqual([{ name: 'Price', data_type: 'monetary', extra_data: { default_currency: 'CHF' } }]);
  });

  test.describe('with a name that is taken', () => {
    test.use({ expectedMessages: [/status of 400/] });

    test('has the reason at the name', async ({ page }) => {
      await page.goto(address);
      await button(page, 'New custom field').click();
      await named(dialog(page)).fill('Amount');
      await button(dialog(page), 'Create').click();
      await expect(named(dialog(page))).toHaveAccessibleDescription(/already/);
    });
  });
});

test.describe('a field that exists', () => {
  test('keeps its type, and a new name alone sends no choices', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    const sent = changes(page);
    await edit(page, 'State');
    const type = dialog(page).getByRole('textbox', { name: 'Type' });
    await expect(type).not.toBeEditable();
    await expect(type).toHaveAccessibleDescription(/The type of a field stays/);
    await named(dialog(page)).fill('Progress');
    await save(page);
    await expect(row(page, 'Progress')).toBeVisible();
    expect(sent).toEqual([{ name: 'Progress' }]);
    expect(await labels(page, id)).toEqual(['Open', 'Paid']);
  });

  test('gives a choice another name, and the documents show it', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await give(page, 101, id, 'open');
    await edit(page, 'State');
    await choice(page, 1).fill('Not paid');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect((await stored(page, id)).extra_data?.select_options).toEqual([
      { id: 'open', label: 'Not paid' },
      { id: 'paid', label: 'Paid' },
    ]);
    await page.goto('documents/101/details');
    await expect(page.getByRole('combobox', { name: 'State' })).toHaveValue('Not paid');
  });

  test('loses a stored choice only after a question, and a new one without', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await give(page, 101, id, 'open');
    const sent = changes(page);
    await edit(page, 'State');
    await button(dialog(page), /^Remove the choice \W*Open/).click();
    const asked = dialog(page).getByRole('group', { name: 'Remove this choice?' });
    await expect(asked).toBeFocused();
    await expect(asked).toContainText(/1\W* document has the choice “\W*Open\W*” and loses this value/);
    // Escape is for the question, and the entries of the dialog stay.
    await page.keyboard.press('Escape');
    await expect(asked).toHaveCount(0);
    await expect(button(dialog(page), /^Remove the choice \W*Open/)).toBeFocused();
    await expect(choice(page, 1)).toHaveValue('Open');
    await button(dialog(page), /^Remove the choice \W*Open/).click();
    await button(asked, 'Remove the choice').click();
    await expect(choice(page, 1)).toHaveValue('Paid');
    await expect(choice(page, 1)).toBeFocused();
    await button(dialog(page), 'Add a choice').click();
    await page.keyboard.type('Late');
    await button(dialog(page), /^Remove the choice \W*Late/).click();
    await expect(asked).toHaveCount(0);
    await expect(choice(page, 2)).toHaveCount(0);
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(sent).toEqual([
      { extra_data: { select_options: [{ id: 'paid', label: 'Paid' }] }, removed_options: ['open'] },
    ]);
    expect(await valuesOf(page, 101)).toEqual([{ field: id, value: null }]);
  });

  test('names the least number of documents to a user who does not see all of them', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    for (const document of [101, 102]) await give(page, document, id, 'open');
    const permissions = ['view_uisettings', 'view_document', 'view_customfield', 'change_customfield'];
    await asUser(page, { permissions });
    await edit(page, 'State');
    await button(dialog(page), /^Remove the choice \W*Open/).click();
    const asked = dialog(page).getByRole('group', { name: 'Remove this choice?' });
    await expect(asked).toContainText(/At least \W*2\W* documents have the choice “\W*Open/);
  });

  test.describe('on a server that cannot count', () => {
    test.use({ expectedMessages: [/status of 500/] });

    test('asks about a choice without the number', async ({ page }) => {
      await selection(page, 'State', ['Open', 'Paid']);
      await edit(page, 'State');
      await page.route(/\/api\/documents\/\?/, (route) => route.fulfill({ status: 500 }));
      await button(dialog(page), /^Remove the choice \W*Open/).click();
      const asked = dialog(page).getByRole('group', { name: 'Remove this choice?' });
      await expect(asked).toContainText(/Every document with the choice “\W*Open\W*” loses this value/);
      await button(asked, 'Remove the choice').click();
      await expect(choice(page, 1)).toHaveValue('Paid');
    });
  });

  test('can have another order, with the keys too', async ({ page }) => {
    const id = await selection(page, 'State', ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I']);
    await edit(page, 'State');
    await dialog(page).getByRole('button', { name: 'Next page' }).click();
    await expect(choice(page, 9)).toHaveValue('I');
    await button(dialog(page), /^Move \W*I\W* up/).focus();
    await page.keyboard.press('Enter');
    // It is on the first page now, and the focus went with it.
    await expect(choice(page, 8)).toHaveValue('I');
    await expect(button(dialog(page), /^Move \W*I\W* up/)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(choice(page, 7)).toHaveValue('I');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['A', 'B', 'C', 'D', 'E', 'F', 'I', 'G', 'H']);
  });

  test('marks empty and double choices, and goes to the first one', async ({ page }) => {
    const id = await selection(page, 'State', ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I']);
    const sent = changes(page);
    await edit(page, 'State');
    await choice(page, 2).fill('A');
    await expect(choice(page, 2)).toHaveAccessibleDescription('Another choice has this name too.');
    await choice(page, 1).fill('');
    await expect(choice(page, 1)).toHaveAccessibleDescription('This choice needs a name.');
    await dialog(page).getByRole('button', { name: 'Next page' }).click();
    await save(page);
    await expect(choice(page, 1)).toBeFocused();
    await expect(dialog(page)).toContainText('Nothing was saved.');
    expect(sent).toEqual([]);
    await choice(page, 1).fill('Z');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect((await labels(page, id))?.slice(0, 2)).toEqual(['Z', 'A']);
  });
});

test.describe('somebody else', () => {
  test.use({ expectedMessages: [/status of 409/] });

  test('has added a choice while the dialog was open, and it stays', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await edit(page, 'State');
    await setChoices(page, id, [
      ['open', 'Open'],
      ['paid', 'Paid'],
      ['late', 'Late'],
    ]);
    await choice(page, 1).fill('Not paid');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Not paid', 'Paid', 'Late']);
  });

  test('has added a choice with the same name, and the user sees the second one before the save', async ({
    page,
  }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    const sent = changes(page);
    await edit(page, 'State');
    await button(dialog(page), 'Add a choice').click();
    await page.keyboard.type('Late');
    await setChoices(page, id, [
      ['open', 'Open'],
      ['paid', 'Paid'],
      ['late', 'Late'],
    ]);
    await save(page);
    await expect(dialog(page)).toContainText('Nothing was saved.');
    await expect(dialog(page).getByText('Another choice has this name too.')).toHaveCount(1);
    await expect(choice(page, 4)).toHaveValue('Late');
    await expect(choice(page, 4)).toBeFocused();
    expect(sent).toEqual([]);
    await choice(page, 4).fill('Too late');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Open', 'Paid', 'Late', 'Too late']);
  });

  test('adds one between the reading and the writing, and a document has it already', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    const sent = changes(page);
    await edit(page, 'State');
    let isFirst = true;
    await page.route(`**/api/custom_fields/${id}/`, async (route) => {
      if (route.request().method() === 'PATCH' && isFirst) {
        isFirst = false;
        await setChoices(page, id, [
          ['open', 'Open'],
          ['paid', 'Paid'],
          ['late', 'Late'],
        ]);
        await give(page, 101, id, 'late');
      }
      await route.continue();
    });
    await button(dialog(page), /^Remove the choice \W*Paid/).click();
    await button(dialog(page), 'Remove the choice').click();
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(sent).toHaveLength(2);
    expect(await labels(page, id)).toEqual(['Open', 'Late']);
    expect(await valuesOf(page, 101)).toEqual([{ field: id, value: 'late' }]);
  });

  test('changes the choices again and again, and the user reads that in plain words', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    const sent = changes(page);
    await edit(page, 'State');
    let isBusy = true;
    await page.route(`**/api/custom_fields/${id}/`, (route) =>
      isBusy && route.request().method() === 'PATCH'
        ? route.fulfill({ status: 409, json: { detail: 'Read `removed_options` again.' } })
        : route.continue(),
    );
    await choice(page, 1).fill('Not paid');
    await save(page);
    await expect(dialog(page)).toContainText('Other people are changing the choices of this field');
    await expect(dialog(page)).not.toContainText('removed_options');
    expect(sent).toHaveLength(3);
    isBusy = false;
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Not paid', 'Paid']);
  });

  test('has given the same choice another name, and the user decides', async ({ page }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    const sent = changes(page);
    await edit(page, 'State');
    await choice(page, 1).fill('Not paid');
    await setChoices(page, id, [
      ['open', 'Waiting'],
      ['paid', 'Paid'],
    ]);
    await save(page);
    await expect(dialog(page)).toContainText(
      /renamed the choice “\W*Open\W*” to “\W*Not paid\W*”. Somebody else now calls it “\W*Waiting/,
    );
    expect(sent).toEqual([]);
    await button(dialog(page), 'Keep my name').click();
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Not paid', 'Paid']);
  });

  for (const { answer, left } of [
    { answer: 'Keep it', left: ['Open', 'Paid in full'] },
    { answer: 'Remove the choice', left: ['Open'] },
  ])
    test(`has renamed a choice that the user removes: "${answer}"`, async ({ page }) => {
      const id = await selection(page, 'State', ['Open', 'Paid']);
      await give(page, 101, id, 'paid');
      await edit(page, 'State');
      await button(dialog(page), /^Remove the choice \W*Paid/).click();
      await button(dialog(page), 'Remove the choice').click();
      await setChoices(page, id, [
        ['open', 'Open'],
        ['paid', 'Paid in full'],
      ]);
      await save(page);
      await expect(dialog(page)).toContainText(
        /You remove the choice “\W*Paid\W*”. Somebody else now calls it “\W*Paid in full/,
      );
      expect(await valuesOf(page, 101)).toEqual([{ field: id, value: 'paid' }]);
      await button(dialog(page), answer).click();
      await save(page);
      await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
      expect(await labels(page, id)).toEqual(left);
      expect(await valuesOf(page, 101)).toEqual([{ field: id, value: left.length > 1 ? 'paid' : null }]);
    });

  test('has removed a choice that the user has renamed, and its old ID does not come back', async ({
    page,
  }) => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await edit(page, 'State');
    await choice(page, 1).fill('Not paid');
    await setChoices(page, id, [['paid', 'Paid']]);
    await save(page);
    await expect(dialog(page)).toContainText(/has removed the choice that you have called “\W*Not paid/);
    await button(dialog(page), 'Add it as a new choice').click();
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    const choices = (await stored(page, id)).extra_data?.select_options ?? [];
    expect(choices.map(({ label }) => label)).toEqual(['Paid', 'Not paid']);
    expect(choices[1]?.id).not.toBe('open');
  });
});

test.describe('a server that does not answer', () => {
  test.use({ expectedMessages: [/Failed to load|Load failed|NetworkError|access control/] });

  /** The server takes the next change, and nothing more arrives here until the result is called. */
  const loseAnswer = async (page: Page, id: number): Promise<() => void> => {
    let isAway = false;
    let isBack = false;
    await page.route(`**/api/custom_fields/${id}/`, async (route) => {
      if (isBack) return route.continue();
      if (isAway) return route.abort();
      if (route.request().method() !== 'PATCH') return route.continue();
      isAway = true;
      await route.fetch();
      return route.abort();
    });
    return () => {
      isBack = true;
    };
  };
  /** The dialog after a save with the new choice "Late", which the server has, and nobody knows it here. */
  const withLate = async (page: Page): Promise<number> => {
    const id = await selection(page, 'State', ['Open', 'Paid']);
    await edit(page, 'State');
    const comeBack = await loseAnswer(page, id);
    await button(dialog(page), 'Add a choice').click();
    await page.keyboard.type('Late');
    await save(page);
    await expect(dialog(page)).toContainText('nobody knows yet whether it has your changes');
    comeBack();
    return id;
  };

  test('can have documents with the new choice, and the question does not say that there are none', async ({
    page,
  }) => {
    await withLate(page);
    const counted: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('custom_field_query')) counted.push(request.url());
    });
    await button(dialog(page), /^Remove the choice \W*Late/).click();
    const asked = dialog(page).getByRole('group', { name: 'Remove this choice?' });
    await page.waitForLoadState('networkidle');
    await expect(asked).toContainText(/Every document with the choice “\W*Late\W*” loses this value/);
    // Nobody can ask for a choice whose ID is not known.
    expect(counted).toEqual([]);
  });

  test('has the change already, and the next save does not add the choice twice', async ({ page }) => {
    const id = await withLate(page);
    const sent = changes(page);
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Open', 'Paid', 'Late']);
    expect(sent).toEqual([]);
  });

  test('gets everything with the next save that the user has entered since then', async ({ page }) => {
    const id = await withLate(page);
    await named(dialog(page)).fill('Payment of the bill');
    await choice(page, 1).fill('Not paid');
    await button(dialog(page), /^Remove the choice \W*Paid/).click();
    await button(dialog(page), 'Remove the choice').click();
    await button(dialog(page), 'Add a choice').click();
    await page.keyboard.type('Extra');
    await save(page);
    await expect(notice(page, /^Saved: \W*Payment of the bill/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Not paid', 'Late', 'Extra']);
    expect((await stored(page, id)).name).toBe('Payment of the bill');
  });

  test('loses the new choice again when the user has taken it back since then, after a question', async ({
    page,
  }) => {
    const id = await withLate(page);
    await button(dialog(page), /^Remove the choice \W*Late/).click();
    // Documents can have it already.
    await expect(dialog(page).getByRole('group', { name: 'Remove this choice?' })).toBeFocused();
    await button(dialog(page), 'Remove the choice').click();
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Open', 'Paid']);
  });

  test('has the choice once, also when somebody else has changed the field after it', async ({ page }) => {
    const id = await withLate(page);
    const [open, paid, late] = (await stored(page, id)).extra_data?.select_options ?? [];
    await setChoices(page, id, [
      [open?.id ?? '', 'Open'],
      [paid?.id ?? '', 'Paid'],
      [late?.id ?? '', 'Late'],
      ['refused', 'Refused'],
    ]);
    await choice(page, 1).fill('Not paid');
    await save(page);
    await expect(notice(page, /^Saved: \W*State/)).toBeVisible();
    expect(await labels(page, id)).toEqual(['Not paid', 'Paid', 'Late', 'Refused']);
  });
});

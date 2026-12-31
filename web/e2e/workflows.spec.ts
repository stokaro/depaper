import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, test } from './test.ts';

type Workflow = components['schemas']['Workflow'];

const button = (place: Locator | Page, name: string | RegExp) =>
  place.getByRole('button', { name, exact: typeof name === 'string' });
const field = (place: Locator | Page, name: string) => place.getByRole('textbox', { name, exact: true });
const dialog = (page: Page) => page.getByRole('dialog', { name: /workflow$/ });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });
/** A trigger or an action, by its number and its type. */
const entry = (page: Page, title: string) => {
  const [number, name] = title.split('. ');
  // Fluent puts invisible marks around both.
  const words = new RegExp(`^\\W*${number}\\W*\\. \\W*${name}\\b`);
  return dialog(page)
    .locator('details details')
    .filter({ has: page.getByRole('heading', { level: 4, name: words }) });
};
const openEntry = async (page: Page, name: string) => {
  const one = entry(page, name);
  if (!(await one.evaluate((details: HTMLDetailsElement) => details.open)))
    await one.locator('summary').first().click();
  return one;
};
const choose = async (place: Locator, now: string, next: string) => {
  await button(place, new RegExp(`^${now}`)).click();
  await place.page().getByRole('option', { name: next, exact: true }).click();
};
const pick = async (place: Locator, name: string, value: string) => {
  await place.getByRole('combobox', { name, exact: true }).fill(value);
  await place.page().getByRole('option', { name: value }).first().click();
  await place.page().keyboard.press('Escape');
};

const workflows = async (page: Page): Promise<Workflow[]> =>
  (await (await page.request.get('api/workflows/')).json()).results;

function sent(page: Page): { method: string; data: Record<string, unknown> }[] {
  const all: { method: string; data: Record<string, unknown> }[] = [];
  page.on('request', (request) => {
    if (/\/api\/workflows\/(?:[0-9]+\/)?$/.test(request.url()) && request.method() !== 'GET')
      all.push({ method: request.method(), data: request.postDataJSON() ?? {} });
  });
  return all;
}

test.beforeEach(({ page }) => ownArchive(page));

test.describe('the list', () => {
  test('says when a workflow runs, and which part of it does not', async ({ page }) => {
    await page.goto('workflows');
    await expect(row(page, 'Letters of the bank')).toContainText('Import started');
    await expect(row(page, 'Letters of the bank')).toContainText('Document added');
    await expect(row(page, 'Letters of the bank')).not.toContainText('Depaper does not have this yet');
    const partly = row(page, 'Tell the accountant');
    await expect(partly).toContainText('Only a part of this workflow runs.');
    await expect(partly).toContainText('Mail is paused');
    await expect(partly).toContainText('"Move to trash" waits for the other actions.');
    await expect(row(page, 'Clean up')).toContainText('Run history is missing.');
    await expect(row(page, 'Clean up')).toContainText('Off');
  });

  test('lets an administrator review the recipients of a restored action', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, /^Edit \W*Tell the accountant/).click();
    const box = dialog(page).getByRole('checkbox', { name: /I reviewed the recipients/ });
    await expect(box).not.toBeChecked();
    await expect(dialog(page)).toContainText('accounting@example.org');
    await box.locator('xpath=ancestor::label').click();
    await expect(box).toBeChecked();
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(row(page, 'Tell the accountant')).not.toContainText('Mail is paused');
    expect(requests.at(-1)?.data).toEqual({
      actions: [
        { id: 23, type: 1 },
        {
          id: 24,
          type: 3,
          email: {
            subject: '{{ doc_title }}',
            body: 'A new invoice: {{ doc_url }}',
            to: 'accounting@example.org',
            include_document: true,
          },
        },
        { id: 25, type: 6 },
      ],
    });
  });

  test('approves a webhook without enabling mail on a restored rule', async ({ page }) => {
    const webhook = {
      url: 'https://receiver.example.test/invoices',
      headers: { 'X-Team': 'office' },
      use_params: true,
      params: { title: '{{ doc_title }}' },
      as_json: true,
      body: null,
      include_document: true,
    };
    const setup = await page.request.patch('api/workflows/2/', {
      data: {
        webhook_needs_review: true,
        actions: [
          { id: 24, type: 3 },
          { type: 4, webhook },
        ],
      },
    });
    expect(setup.ok()).toBe(true);
    const requests = sent(page);
    await page.goto('workflows');
    const rule = row(page, 'Tell the accountant');
    await expect(rule).toContainText('Webhooks are paused');
    await button(page, /^Edit \W*Tell the accountant/).click();
    const box = dialog(page).getByRole('checkbox', { name: /I reviewed all destinations/ });
    await expect(box).not.toBeChecked();
    await expect(dialog(page)).toContainText(webhook.url);
    await expect(dialog(page).getByText('title', { exact: true })).toBeVisible();
    await expect(dialog(page).getByText('X-Team', { exact: true })).toBeVisible();
    const hook = await openEntry(page, '2. Send a webhook');
    await expect(hook).toContainText('The original and all parameters');
    await field(hook, 'Address').fill('https://receiver.example.test/bills');
    const headers = hook.getByRole('group', { name: 'Headers' });
    const value = headers.getByRole('textbox', { name: /^Value\W*1\b/ });
    await expect(value).toHaveValue('');
    await value.fill('office');
    await box.press('Space');
    await expect(box).toBeChecked();
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(rule).not.toContainText('Webhooks are paused');
    await expect(rule).toContainText('Mail is paused');
    expect(requests.at(-1)?.data).toEqual({
      approve_webhooks: true,
      actions: [
        { id: 24, type: 3 },
        { id: 101, type: 4, webhook: { ...webhook, url: 'https://receiver.example.test/bills' } },
      ],
    });
  });

  test('does not offer an editor control of outgoing mail', async ({ page }) => {
    await asUser(page, {
      is_superuser: false,
      permissions: ['view_uisettings', 'view_workflow', 'change_workflow', 'add_workflow'],
    });
    await page.goto('workflows');
    const protectedRule = row(page, 'Tell the accountant');
    await expect(protectedRule).toContainText('Mail is paused');
    await expect(button(protectedRule, /^Edit /)).toHaveCount(0);
    await expect(button(page, /^Edit \W*Letters of the bank/)).toBeVisible();
  });

  test('turns a workflow off, and changes nothing else', async ({ page }) => {
    const requests = sent(page);
    const before = (await workflows(page))[0];
    await page.goto('workflows');
    const box = page.getByRole('checkbox', { name: /^\W*Letters of the bank\W* is on$/ });
    await expect(box).toBeChecked();
    await box.locator('xpath=ancestor::label').click();
    await expect(box).not.toBeChecked();
    await expect.poll(async () => (await workflows(page))[0]).toEqual({ ...before, enabled: false });
    expect(requests).toEqual([{ method: 'PATCH', data: { enabled: false } }]);
  });

  test('turns a workflow that trashes everything on only after a question', async ({ page }) => {
    const requests = sent(page);
    const preview = page.waitForRequest('**/api/workflows/schedule_preview/');
    await page.goto('workflows');
    const box = page.getByRole('checkbox', { name: /^\W*Clean up\W* is on$/ });
    await box.locator('xpath=ancestor::label').click();
    const question = page.getByRole('alertdialog', { name: 'Turn this workflow on?' });
    await expect(question).toContainText('Run history is missing.');
    expect((await preview).postDataJSON()).toEqual({ workflow: 3, triggers: [{ id: 14, type: 4 }] });
    await expect(question).toContainText(/Documents due now: \u2068?50\u2069?/);
    await expect(question).toContainText(
      'Without a filter, this workflow moves every document to the trash.',
    );
    await button(question, 'Cancel').click();
    expect(requests).toEqual([]);
    await box.locator('xpath=ancestor::label').click();
    await button(question, 'Turn it on').click();
    await expect(box).toBeChecked();
    await expect.poll(() => requests).toEqual([{ method: 'PATCH', data: { enabled: true } }]);
  });

  test('checks for a changed rule before enabling it and after confirmation', async ({ page }) => {
    const change = (filter_filename: string | null, order = 2) =>
      page.request.patch('api/workflows/3/', {
        data: { order, triggers: [{ id: 14, type: 2, filter_filename }] },
      });
    await change('*.pdf');
    const requests = sent(page);
    await page.goto('workflows');
    const box = page.getByRole('checkbox', { name: /^\W*Clean up\W* is on$/ });
    await expect(box).not.toBeChecked();
    await change(null);
    await box.locator('xpath=ancestor::label').click();
    await expect(page.getByText('The workflow changed. Review it before turning it on.')).toBeVisible();
    expect(requests).toEqual([]);
    await box.locator('xpath=ancestor::label').click();
    await expect(button(page, 'Turn it on')).toBeVisible();
    await change(null, 10);
    await button(page, 'Turn it on').click();
    await expect(row(page, 'Clean up')).toContainText('10');
    await expect(box).not.toBeChecked();
    expect(requests).toEqual([]);
  });

  test('copies a workflow, and the original keeps its triggers and actions', async ({ page }) => {
    const [before] = await workflows(page);
    await page.goto('workflows');
    await button(page, /^Copy \W*Letters of the bank/).click();
    await expect(page.getByRole('dialog', { name: 'New workflow' })).toBeVisible();
    await button(dialog(page), 'Cancel').click();
    const box = page.getByRole('checkbox', { name: /^\W*Letters of the bank\W* is on$/ });
    await box.locator('xpath=ancestor::label').click();
    await expect.poll(async () => (await workflows(page))[0]).toEqual({ ...before, enabled: false });

    await button(page, /^Copy \W*Letters of the bank/).click();
    await expect(field(dialog(page), 'Name')).toHaveValue(/^Copy of \W?Letters of the bank/);
    await button(dialog(page), 'Create').click();
    await expect(dialog(page)).toHaveCount(0);
    const all = await workflows(page);
    const copy = all.find(({ name }) => name.startsWith('Copy of'));
    expect(copy?.triggers.map(({ filter_filename }) => filter_filename)).toEqual(['*bank*', null]);
    expect(copy?.actions[0]?.assign_title).toBe('{{ created_year }} {{ correspondent }}');
    const ids = (one?: Workflow) => [...(one?.triggers ?? []), ...(one?.actions ?? [])].map(({ id }) => id);
    expect(ids(copy).filter((id) => ids(before).includes(id))).toEqual([]);
  });

  test('deletes a workflow after a question', async ({ page }) => {
    await page.goto('workflows');
    await button(page, /^Delete \W*Clean up/).click();
    const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
    await expect(question).toContainText('The documents stay as they are.');
    await button(question, 'Delete').click();
    await expect(row(page, 'Clean up')).toHaveCount(0);
  });

  test('has no buttons for a user who may only see it', async ({ page }) => {
    await asUser(page, { permissions: ['view_uisettings', 'view_workflow'] });
    await page.goto('workflows');
    await expect(row(page, 'Clean up')).toBeVisible();
    await expect(page.locator('main').getByRole('button')).toHaveCount(0);
    for (const box of await page.locator('main').getByRole('checkbox').all())
      await expect(box).toBeDisabled();
  });
});

test.describe('the editor', () => {
  test.use({ expectedMessages: [/status of (400|500)/] });

  test('shows an invalid trigger inside a collapsed section', async ({ page }) => {
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Missing filter');
    await button(dialog(page), 'Add a trigger').click();
    await dialog(page)
      .getByRole('heading', { name: /^When it runs/ })
      .click();
    await button(dialog(page), 'Create').click();
    await expect(field(dialog(page), 'Name of the file')).toBeFocused();
  });

  test('leaves sorting to show the rejected action', async ({ page }) => {
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    await field(await openEntry(page, '1. Assign'), 'Title').fill('{{ wrong }}');
    await button(dialog(page), 'Change the order').click();
    await button(dialog(page), 'Save').click();
    await expect(field(dialog(page), 'Title')).toHaveAccessibleDescription(/no placeholder/);
  });

  test('asks separately before removing a new action in the same position', async ({ page }) => {
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await button(dialog(page), 'Add an action').click();
    const assign = entry(page, '1. Assign');
    await button(assign, /^\W?Remove this action/).click();
    await button(assign, 'Remove').click();
    await expect(assign).toHaveCount(0);
    await button(dialog(page), 'Add an action').click();
    await expect(button(assign, /^\W?Remove this action/)).toBeVisible();
    await expect(button(assign, 'Remove')).toHaveCount(0);
  });

  test('reviews a changed trigger before saving new actions', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    await button(dialog(page), 'Add an action').click();
    await choose(entry(page, '3. Assign'), 'Assign', 'Move to trash');
    await page.request.patch('api/workflows/1/', { data: { triggers: [{ type: 2 }] } });
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toContainText('Somebody else has changed this entry');
    await expect(dialog(page)).toContainText('moves every document to the trash');
    expect(requests).toEqual([]);
  });

  test('explains where the original goes when the workflow skips an import', async ({ page }) => {
    const saved = await page.request.patch('api/workflows/1/', {
      data: { triggers: [{ type: 1, filter_filename: '*.txt' }], actions: [{ type: 6 }] },
    });
    expect(saved.ok()).toBe(true);
    await page.goto('workflows');
    const workflow = row(page, 'Letters of the bank');
    await expect(workflow).toContainText('"Move to trash" saves the original with the task');
    await expect(workflow).not.toContainText('Only a part of this workflow runs.');
    await button(page, /^Edit \W*Letters of the bank/).click();
    const action = await openEntry(page, '1. Move to trash');
    await expect(action).toContainText('It creates no document or trash entry.');
  });

  test('renames an old workflow without rewriting its unfiltered import trigger', async ({ page }) => {
    const requests = sent(page);
    await page.request.patch('api/workflows/1/', {
      data: { triggers: [{ id: 11, type: 1, filter_filename: null, filter_mailrule: null }] },
    });
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    await field(dialog(page), 'Name').fill('Every file');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests).toEqual([{ method: 'PATCH', data: { name: 'Every file' } }]);
  });

  test('counts documents due before saving a new schedule and refreshes the count after a change', async ({
    page,
  }) => {
    const requests = sent(page);
    await page.route('**/api/workflows/schedule_preview/', (route) => {
      const offset = route.request().postDataJSON().triggers[0].schedule_offset_days;
      return route.fulfill({ json: { due: Math.abs(offset) === 7 ? 8 : 50, all_documents: false } });
    });
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Reminders');
    await button(dialog(page), 'Add a trigger').click();
    await choose(entry(page, '1. Import started'), 'Import started', 'On a schedule');
    await expect(dialog(page)).toContainText(/Documents due now: \u2068?50\u2069?/);
    await expect(dialog(page)).toContainText('only documents you can see');
    expect(requests).toEqual([]);
    await dialog(page).getByLabel('Days', { exact: true }).fill('7');
    await expect(dialog(page)).toContainText(/Documents due now: \u2068?8\u2069?/);
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Reminders')).toContainText('On a schedule');
    expect(requests).toHaveLength(1);
  });

  test('keeps a restored workflow off if the count is unknown', async ({ page }) => {
    const requests = sent(page);
    await page.route('**/api/workflows/schedule_preview/', (route) =>
      route.fulfill({ json: { due: null, all_documents: true } }),
    );
    await page.goto('workflows');
    const box = page.getByRole('checkbox', { name: /^\W*Clean up\W* is on$/ });
    await box.locator('xpath=ancestor::label').click();
    const question = page.getByRole('alertdialog', { name: 'Turn this workflow on?' });
    await expect(question).toContainText('The server could not count the documents.');
    await expect(button(question, 'Turn it on')).toBeDisabled();
    await button(question, 'Cancel').click();
    await expect(box).not.toBeChecked();
    expect(requests).toEqual([]);
  });

  test('keeps an unresolved title in a custom field filter until the user clears it', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Related contracts');
    await button(dialog(page), 'Add a trigger').click();
    await choose(entry(page, '1. Import started'), 'Import started', 'Document added');
    const trigger = entry(page, '1. Document added');
    await button(trigger, 'Add a condition').click();
    await page.getByRole('menuitem', { name: 'Custom fields' }).click();
    await choose(trigger, 'Choose a field', 'Belongs to');
    await choose(trigger, 'Has the field', 'Links to all');
    const links = trigger.getByRole('combobox', { name: 'Belongs to' });
    await links.fill('Piano');
    await page.getByRole('option', { name: /Piano/ }).first().click();
    await page.keyboard.press('Escape');
    const selected = trigger.getByRole('grid', { name: 'Belongs to' }).getByRole('row');
    await expect(selected).toContainText('Piano');
    await links.fill('missing title 88888');
    await page.keyboard.press('Tab');
    await expect(trigger.getByText('This name is not in the list.')).toBeVisible();
    await expect(selected).toContainText('Piano');
    await button(dialog(page), 'Create').click();
    await expect(dialog(page)).toBeVisible();
    expect(requests).toEqual([]);
    await links.fill('');
    await page.keyboard.press('Tab');
    await expect(selected).toContainText('Piano');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Related contracts')).toBeVisible();
    expect(requests[0]?.data.triggers).toMatchObject([
      { filter_custom_field_query: expect.stringMatching(/"contains",\[\d+\]/) },
    ]);
  });

  test('builds a custom field filter and blocks a workflow with an unfinished condition', async ({
    page,
  }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Due soon');
    await button(dialog(page), 'Add a trigger').click();
    await choose(entry(page, '1. Import started'), 'Import started', 'Document added');
    const trigger = entry(page, '1. Document added');
    const add = async () => {
      await button(trigger, 'Add a condition').click();
      await page.getByRole('menuitem', { name: 'Custom fields' }).click();
    };
    await add();
    await button(trigger, 'Remove condition').click();
    await expect(button(trigger, /Choose a field/)).toHaveCount(0);
    await add();
    await choose(trigger, 'Choose a field', 'Valid until');
    await choose(trigger, 'Has the field', 'On or before');
    await button(dialog(page), 'Create').click();
    await expect(dialog(page)).toBeVisible();
    expect(requests).toEqual([]);
    await choose(trigger, 'Specific day', 'In the future');
    await field(trigger, 'Number').fill('14');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Due soon')).toBeVisible();
    expect(requests[0]?.data.triggers).toMatchObject([
      { type: 2, filter_custom_field_query: '["OR",[[4,"lte","in 14 days"]]]' },
    ]);
  });

  test('creates a workflow that gives a tag', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('My workflow');
    await button(dialog(page), 'Add a trigger').click();
    await choose(entry(page, '1. Import started'), 'Import started', 'By hand');
    await expect(entry(page, '1. By hand').getByText('nothing starts it yet')).toHaveCount(0);
    await button(dialog(page), 'Add an action').click();
    await pick(entry(page, '1. Assign'), 'Tags', 'House');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'My workflow')).toContainText('By hand');
    expect(requests).toHaveLength(1);
    expect(requests[0]?.data).toMatchObject({
      name: 'My workflow',
      order: 0,
      enabled: true,
      triggers: [{ type: 5, matching_algorithm: 0 }],
      actions: [{ type: 1, assign_tags: [4] }],
    });
    // Nothing of another type goes along.
    expect(JSON.stringify(requests[0]?.data.actions)).not.toMatch(/remove_|webhook/);
  });

  test('keeps an incomplete date when changing action types until its field is removed', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Date check');
    await button(dialog(page), 'Add an action').click();
    const assign = entry(page, '1. Assign');
    await pick(assign, 'Custom fields', 'Valid until');
    await field(assign, 'Valid until').fill('12/');
    await choose(assign, 'Assign', 'Move to trash');
    await choose(entry(page, '1. Move to trash'), 'Move to trash', 'Assign');
    await expect(field(assign, 'Valid until')).toHaveValue('12/');
    await button(dialog(page), 'Create').click();
    await expect(dialog(page)).toBeVisible();
    expect(requests).toEqual([]);
    await button(assign, /Remove .*Valid until/).click();
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Date check')).toBeVisible();
    expect(requests).toHaveLength(1);
    expect(JSON.stringify(requests[0]?.data.actions)).not.toContain('12/');
  });

  test('wants a filter for the beginning of an import, at its trigger', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Everything');
    await button(dialog(page), 'Add a trigger').click();
    const one = entry(page, '1. Import started');
    await one.locator('summary').click();
    await button(dialog(page), 'Create').click();
    // The entry opens again, and the first field with a problem has the focus.
    await expect(field(one, 'Name of the file')).toBeFocused();
    await expect(field(one, 'Name of the file')).toHaveAccessibleDescription(
      /Otherwise the workflow is for every/,
    );
    expect(requests).toEqual([]);
    await field(one, 'Path in the consumption folder').fill('*/Bank/*');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Everything')).toBeVisible();
    expect(requests[0]?.data.triggers).toEqual([
      { type: 1, sources: [1, 2, 3, 4], filter_filename: null, filter_path: '*/Bank/*' },
    ]);
  });

  test('changes the order of the actions with the keyboard', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    await button(dialog(page), 'Change the order').press('Enter');
    await button(dialog(page), /^Move \W*2\W*. \W*Remove\W* up/).press('Enter');
    await button(dialog(page), 'The order is right').press('Enter');
    await expect(entry(page, '1. Remove')).toBeVisible();
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    // The entries themselves have not changed.
    expect(requests.at(-1)?.data).toEqual({
      actions: [
        { id: 22, type: 2 },
        { id: 21, type: 1 },
      ],
    });
    expect((await workflows(page))[0]?.actions.map(({ id }) => id)).toEqual([22, 21]);
  });

  test('takes a list away only from its own action', async ({ page }) => {
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    const assign = await openEntry(page, '1. Assign');
    const remove = await openEntry(page, '2. Remove');
    const list = remove.getByRole('combobox', { name: /^\W*Tags\W* to remove/ });
    await expect(list).toBeVisible();
    await button(remove, /^Remove some/).click();
    await page.getByRole('option', { name: 'Remove all' }).click();
    await expect(list).toHaveCount(0);
    await expect(assign.getByRole('combobox', { name: 'Tags', exact: true })).toBeEnabled();
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect((await workflows(page))[0]?.actions[1]).toMatchObject({ remove_all_tags: true, remove_tags: [1] });
  });

  test('shows the reason of the server at its action, and opens it', async ({ page }) => {
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    const assign = await openEntry(page, '1. Assign');
    await field(assign, 'Title').fill('{{ wrong }}');
    await assign.locator('summary').click();
    await button(dialog(page), 'Save').click();
    await expect(field(assign, 'Title')).toHaveAccessibleDescription(/no placeholder with the name "wrong"/);
    await field(assign, 'Title').fill('{{ doc_id }}');
    await expect(field(assign, 'Title')).not.toHaveAccessibleDescription(/no placeholder/);
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
  });

  test('keeps a condition that nobody can read here', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, /^Edit \W*Tell the accountant/).click();
    const added = await openEntry(page, '1. Document added');
    await expect(added.getByText(/\W?1\W? private entry/)).toBeVisible();
    await button(added, 'Add a condition').click();
    await page.getByRole('menuitem', { name: 'Has none of these tags' }).click();
    await pick(added, 'Has none of these tags', 'Car');
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    // The filter with the private type is not touched, and tags come without the ones above them.
    expect(requests.at(-1)?.data).toEqual({ triggers: [{ id: 13, type: 2, filter_has_not_tags: [5] }] });
    await button(page, /^Edit \W*Tell the accountant/).click();
    const again = await openEntry(page, '1. Document added');
    await button(again, /^Remove the condition: \W*Has none of these tags/).click();
    await button(dialog(page), 'Save').click();
    await expect(dialog(page)).toHaveCount(0);
    expect(requests.at(-1)?.data).toEqual({ triggers: [{ id: 13, type: 2, filter_has_not_tags: [] }] });
  });

  test('marks the second header with the same name', async ({ page }) => {
    const requests = sent(page);
    await page.goto('workflows');
    await button(page, 'New workflow').click();
    await field(dialog(page), 'Name').fill('Hook');
    await button(dialog(page), 'Add an action').click();
    await choose(entry(page, '1. Assign'), 'Assign', 'Send a webhook');
    const hook = entry(page, '1. Send a webhook');
    await field(hook, 'Address').fill('https://example.org/hook');
    const headers = hook.getByRole('group', { name: 'Headers' });
    const line = (place: Locator, name: string, number: number) =>
      place.getByRole('textbox', { name: new RegExp(`^${name} \\W?${number}`) });
    await line(headers, 'Name', 1).fill('X-Key');
    await line(headers, 'Value', 1).fill('one');
    await line(headers, 'Name', 2).fill('x-key');
    await expect(line(headers, 'Name', 2)).toHaveAccessibleDescription(/This name is already above/);
    await button(dialog(page), 'Create').click();
    expect(requests).toEqual([]);
    await button(headers, /^Remove line \W?2/).click();
    // The server says it about the whole webhook, and no single field has the reason.
    await field(hook, 'Address').fill('https://no.example/');
    await expect(line(headers, 'Value', 1)).toHaveValue('');
    await button(dialog(page), 'Create').click();
    await expect(line(headers, 'Value', 1)).toHaveAccessibleDescription(/new address/);
    expect(requests).toEqual([]);
    await line(headers, 'Value', 1).fill('test');
    await button(dialog(page), 'Create').click();
    await expect(hook.getByText('Nobody can send a request to this address.')).toBeVisible();
    await field(hook, 'Address').fill('https://example.org/hook');
    await expect(hook.getByText('Nobody can send a request to this address.')).toHaveCount(0);
    await expect(line(headers, 'Value', 1)).toHaveValue('');
    await line(headers, 'Value', 1).fill('one');
    await button(dialog(page), 'Create').click();
    await expect(row(page, 'Hook')).toBeVisible();
    expect(requests.at(-1)?.data.actions).toEqual([
      {
        type: 4,
        webhook: {
          url: 'https://example.org/hook',
          use_params: true,
          as_json: false,
          params: {},
          body: null,
          headers: { 'X-Key': 'one' },
          include_document: false,
        },
      },
    ]);
  });

  test('offers a mail only with a mail server, and still shows a stored one', async ({ page }) => {
    await asUser(page, { ofServer: { email_enabled: false } });
    await page.goto('workflows');
    await button(page, /^Edit \W*Tell the accountant/).click();
    await expect(entry(page, '2. Send a mail')).toBeVisible();
    await button(dialog(page), 'Add an action').click();
    await button(entry(page, '4. Assign'), /^Assign/).click();
    await expect(page.getByRole('option', { name: 'Send a webhook' })).toBeVisible();
    await expect(page.getByRole('option', { name: 'Send a mail' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    // The present one can go away, after a question.
    const mail = await openEntry(page, '2. Send a mail');
    await button(mail, /^\W?Remove this action/).dblclick();
    await expect(entry(page, '2. Send a mail')).toBeVisible();
    await button(mail, 'Remove').click();
    await expect(entry(page, '2. Move to trash')).toBeVisible();
  });

  test('can prepare suggestions before a local grant without enabling manual requests', async ({ page }) => {
    await asUser(page, {
      ofServer: {
        ai_enabled: false,
        workflow_parts: { actions: [1, 2, 3, 4, 6, 7, 8], approved_suggestions: [] },
      },
    });
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    const assign = await openEntry(page, '1. Assign');
    await button(assign, /^Assign/).click();
    await page.getByRole('option', { name: 'Use suggestions' }).click();
    await expect(dialog(page).getByText(/administrator must review the rule/)).toBeVisible();
    await expect(dialog(page).getByText(/up to five examples/)).toBeVisible();
    await expect(dialog(page).getByRole('group', { name: 'Fields to fill in' })).toBeVisible();
  });

  test('offers what the server can do', async ({ page }) => {
    await asUser(page, {
      ofServer: { email_enabled: true, ai_enabled: true, remote_ocr: { configured: true } },
    });
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    const assign = await openEntry(page, '1. Assign');
    await button(assign, /^Assign/).click();
    await expect(page.getByRole('option')).toHaveText([
      'Assign',
      'Remove',
      'Send a mail',
      'Send a webhook',
      'Remove a password',
      'Move to trash',
      'Read the text with a service',
      'Use suggestions',
    ]);
  });

  test('works without one of its lists', async ({ page }) => {
    await page.route('**/api/storage_paths/**', (route) => route.fulfill({ status: 500, json: {} }));
    await page.goto('workflows');
    await button(page, /^Edit \W*Letters of the bank/).click();
    await expect(dialog(page).getByText(/These lists did not load: \W*Storage paths/)).toBeVisible({
      timeout: 40_000,
    });
    await field(dialog(page), 'Name').fill('Without paths');
    await button(dialog(page), 'Save').click();
    await expect(row(page, 'Without paths')).toBeVisible();
  });
});

test.describe('a label in a filter', () => {
  const ask = async (page: Page, list: string, name: string) => {
    await page.goto(`attributes/${list}`);
    await page
      .getByRole('row', { name: new RegExp(`^${name}`) })
      .locator('label')
      .click();
    await button(page, 'Delete').click();
    return page.getByRole('alertdialog', { name: 'Delete for good?' });
  };

  test('goes only after a question with the workflows that are turned off', async ({ page }) => {
    const [bank] = await workflows(page);
    const tag = bank?.triggers[1]?.filter_has_tags[0];
    const { name } = await (await page.request.get(`api/tags/${tag}/`)).json();
    const question = await ask(page, 'tags', name);
    await expect(question).toContainText(/This workflow uses it .* turned off: \W*Letters of the bank/);
    await button(question, 'Cancel').click();
    // This one is only in an action.
    const other = await ask(page, 'tags', 'Car');
    await expect(other).toContainText('Car');
    await expect(other).not.toContainText('workflow');
  });

  test('says it without a name to somebody who may not see workflows', async ({ page }) => {
    const permissions = ['view_uisettings', 'view_tag', 'delete_tag'];
    await asUser(page, { permissions });
    const question = await ask(page, 'tags', 'Car');
    await expect(question).toContainText('If a workflow uses this as a filter, it is turned off.');
    await expect(question).not.toContainText('Letters of the bank');
  });
});

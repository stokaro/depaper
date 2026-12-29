import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import {
  asUser,
  comeBack,
  documentCount,
  expect,
  messages,
  ownArchive,
  shownDocuments,
  test,
  withoutLiveConnection,
} from './test.ts';

type Schemas = components['schemas'];
type Document = Schemas['Document'];

/** Documents without tags, values and an owner. */
const [first, second, third] = [101, 102, 103];
const three = [first, second, third];
const sixty = Array.from({ length: 60 }, (_, index) => index + 1);
const listOf = (ids: readonly number[]) => `documents?id__in=${ids.join()}`;
/** A place in a row or a card where no control is. */
const free = { position: { x: 3, y: 12 } };
const all = ['view_document', 'change_document', 'delete_document', 'view_paperlesstask'];

const bar = (page: Page) => page.getByRole('region', { name: 'Change the selected documents' });
const inMenu = (page: Page, name: string) => page.getByRole('menuitem', { name });
const deleting = (page: Page) => page.getByRole('alertdialog', { name: /^Delete/ });
const reading = (page: Page) => page.getByRole('alertdialog', { name: /^Read .* again\?$/ });
const press = (dialog: Locator, name: string) => dialog.getByRole('button', { name, exact: true }).click();
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });

const stored = async (page: Page, id: number): Promise<Document> =>
  (await page.request.get(`api/documents/${id}/`)).json();
const patch = async (page: Page, id: number, data: object) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
/** The documents that this test has deleted. The trash of each archive begins with some others. */
const trash = async (page: Page): Promise<number[]> => {
  const { results }: { results: Document[] } = await (
    await page.request.get('api/trash/?page_size=100')
  ).json();
  const ids = results.map(({ id }) => id).filter((id) => id < 950_000);
  return ids.toSorted((one, other) => one - other);
};

/** The bodies of the requests to `delete/` or `reprocess/`. */
function requestsTo<Name extends 'delete' | 'reprocess'>(page: Page, name: Name) {
  type Body = Schemas[Name extends 'delete' ? 'DeleteDocumentsRequest' : 'ReprocessDocumentsRequest'];
  const sent: Body[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith(`/api/documents/${name}/`)) sent.push(request.postDataJSON());
  });
  return sent;
}

async function select(page: Page, ids: readonly number[], list = ids): Promise<void> {
  await page.goto(listOf(list));
  for (const id of ids) await page.locator(`[data-document="${id}"]`).click(free);
  await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${ids.length}\\W.*selected$`));
}

/** Selects the whole list, also what is on the next page. */
async function selectAll(page: Page, ids: readonly number[]): Promise<void> {
  await page.goto(listOf(ids));
  await expect(page.locator('[data-document]').first()).toBeVisible();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('a');
  await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${ids.length}\\W.*selected$`));
}

async function choose(
  page: Page,
  name: 'Delete …' | 'Read again …' | 'Run a workflow …' | 'Read form fields …',
): Promise<void> {
  await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
  await inMenu(page, name).click();
}

test.beforeEach(({ page }) => ownArchive(page));

async function failedItem(page: Page, task: string, reason: string) {
  await patch(page, second, { title: 'Broken invoice' });
  await page.route(`**/api/tasks/?task_id=${task}`, (route) =>
    route.fulfill({
      json: {
        count: 1,
        results: [
          {
            task_id: task,
            status: 'failure',
            result_data: {
              error_message: 'One item failed.',
              failed: [{ document_id: second, reason }],
            },
          },
        ],
      },
    }),
  );
}

test.describe('reading form zones', () => {
  const name = 'Read form fields …';
  const ask = (page: Page) => page.getByRole('alertdialog', { name: /^Read form fields/ });
  const form = { id: 7, name: 'Boiler service', enabled: false, zones: [] };
  const enable = async (page: Page, templates = [form], capable = true) => {
    await asUser(page, { ofServer: capable ? { zone_ocr: true } : {} });
    await page.route('**/api/ocr_templates/?**', (route) =>
      route.fulfill({ json: { count: templates.length, results: templates, next: null } }),
    );
    await page.route('**/api/ocr_templates/7/', (route) => route.fulfill({ json: form }));
    const sent: { path: string; body: unknown }[] = [];
    await page.route(/\/documents\/(?:run_zone_ocr|\d+\/run-zone-ocr)\//, (route) => {
      const request = route.request();
      sent.push({ path: request.url().split('/api/')[1] ?? '', body: request.postDataJSON() });
      return route.fulfill({
        json: request.url().includes('run_zone_ocr')
          ? { task_id: 'form-test', result: 'OK' }
          : { result: 'skipped', reason: 'no_template' },
      });
    });
    return sent;
  };

  test('names the unreadable document in the task response', async ({ page }) => {
    await withoutLiveConnection(page);
    await enable(page);
    await failedItem(page, 'form-test', 'ocr_failed');
    await select(page, three);
    await choose(page, name);
    await press(ask(page), 'Read fields');
    const failed = notice(page, /could not finish reading form fields/);
    await failed.getByText('Details').click();
    await expect(failed).toContainText('Could not read the form fields: \u2068Broken invoice\u2069');
  });

  test('sends matching forms for the filtered list with one exclusion', async ({ page }) => {
    const sent = await enable(page);
    await selectAll(page, sixty);
    const kept = (await shownDocuments(page))[0] ?? 0;
    await page.locator(`[data-document="${kept}"]`).click(free);
    await choose(page, name);
    await expect(ask(page)).toContainText('59');
    await press(ask(page), 'Read fields');
    await expect.poll(() => sent.length).toBe(1);
    expect(sent[0]?.path).toBe('documents/run_zone_ocr/');
    expect(sent[0]?.body).toMatchObject({ from_webui: true });
    const body = sent[0]?.body as { documents: number[] };
    expect(body.documents.toSorted((a, b) => a - b)).toEqual(sixty.filter((id) => id !== kept));
    expect(body).not.toHaveProperty('template');
  });

  test('uses the chosen template even if it is disabled', async ({ page }) => {
    const sent = await enable(page, [form, { ...form, id: 8 }]);
    await select(page, three);
    await choose(page, name);
    const choice = ask(page).getByRole('combobox', { name: 'Template' });
    await choice.fill('Boiler');
    await expect(page.getByRole('option', { name: /Boiler service.*#8/ })).toBeVisible();
    await page.getByRole('option', { name: /Boiler service.*#7/ }).click();
    await expect(ask(page)).toContainText('disabled');
    await press(ask(page), 'Read fields');
    await expect.poll(() => sent[0]?.body).toMatchObject({ template: 7, from_webui: true });
  });

  test('stops on a permission change before starting a chosen template', async ({
    page,
    expectedMessages,
  }) => {
    expectedMessages.push(/403/);
    const sent = await enable(page);
    await select(page, three);
    await choose(page, name);
    await ask(page).getByRole('combobox', { name: 'Template' }).fill('Boiler');
    await page.getByRole('option', { name: 'Boiler service' }).click();
    await page.route('**/api/ocr_templates/7/', (route) =>
      route.fulfill({ status: 403, json: { detail: 'Access changed' } }),
    );
    await page.route('**/api/ocr_templates/?**', (route) =>
      route.fulfill({ json: { count: 0, results: [], next: null } }),
    );
    await press(ask(page), 'Read fields');
    await expect(ask(page).getByRole('alert')).toBeVisible();
    await expect(ask(page).getByRole('button', { name: 'Read fields' })).toBeDisabled();
    await press(ask(page), 'Cancel');
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, 'Read again …')).toBeVisible();
    await expect(inMenu(page, name)).toHaveCount(0);
    expect(sent).toEqual([]);
  });

  for (const old of [true, false]) {
    test(`hides the action ${old ? 'on an older server' : 'without visible templates'}`, async ({ page }) => {
      await enable(page, old ? [form] : [], !old);
      await select(page, three);
      await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
      await expect(inMenu(page, 'Read again …')).toBeVisible();
      await expect(inMenu(page, name)).toHaveCount(0);
    });
  }

  test('keeps unsaved entries on cancellation and reads a chosen older version', async ({ page }) => {
    const sent = await enable(page);
    await page.route(`**/api/documents/${first}/?**`, async (route) => {
      const doc = await (await route.fetch()).json();
      const original = doc.versions[0];
      doc.versions = [
        { ...original, id: 901, is_root: false, version_label: 'Report', version_index: 1 },
        { ...original, id: first, version_label: 'Report', is_root: true },
      ];
      await route.fulfill({ json: doc });
    });
    await page.goto(`documents/${first}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('Unsaved words');
    const open = async () => {
      await page.getByRole('button', { name: 'Actions', exact: true }).click();
      await inMenu(page, name).click();
    };
    await open();
    const warning = page.getByRole('alertdialog', { name: 'Use the saved document?' });
    await press(warning, 'Cancel');
    await expect(title).toHaveValue('Unsaved words');
    expect(sent).toEqual([]);
    await open();
    await press(warning, 'Continue');
    await ask(page).getByRole('combobox', { name: 'File version' }).fill('Report');
    await expect(page.getByRole('option', { name: /Report.*#901/ })).toBeVisible();
    await page.getByRole('option', { name: /Report.*#101/ }).click();
    await press(ask(page), 'Read fields');
    await expect
      .poll(() => sent)
      .toEqual([{ path: `documents/${first}/run-zone-ocr/?version=${first}`, body: { from_webui: true } }]);
    await expect(page.getByText('No template matched this document.')).toBeVisible();
    await expect(title).toHaveValue('Unsaved words');
  });
});

test.describe('running a workflow', () => {
  const name = 'Run a workflow …';
  const ask = (page: Page) => page.getByRole('alertdialog', { name: /^Run a workflow/ });
  const switchOf = (page: Page) => ask(page).getByLabel('Ignore the filters');
  const enable = async (page: Page, id = 1, enabled = true) => {
    const data = { enabled, triggers: [{ type: 5 }] };
    expect((await page.request.patch(`api/workflows/${id}/`, { data })).ok()).toBe(true);
  };
  const capture = async (page: Page) => {
    const sent: unknown[] = [];
    await page.route('**/api/documents/bulk_edit/', (route) => {
      sent.push(route.request().postDataJSON());
      return route.fulfill({ json: { task_id: 'workflow-test' } });
    });
    return sent;
  };

  test('leaves the menu alone without an enabled manual trigger', async ({ page }) => {
    await enable(page, 3, false);
    const listed = page.waitForResponse('**/api/workflows/?**');
    await select(page, three);
    expect((await listed).ok()).toBe(true);
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, 'Read again …')).toBeVisible();
    await expect(inMenu(page, name)).toHaveCount(0);
  });

  test('does not ask an older server for manual workflows', async ({ page }) => {
    await enable(page);
    await asUser(page, { permissions: [...all, 'view_workflow'] });
    const asked: string[] = [];
    page.on('request', (request) => {
      if (request.url().includes('/api/workflows/')) asked.push(request.url());
    });
    await select(page, three);
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, 'Read again …')).toBeVisible();
    await expect(inMenu(page, name)).toHaveCount(0);
    expect(asked).toEqual([]);
  });

  test('uses the task details after a live workflow failure', async ({ page }) => {
    const tell = await messages(page);
    await enable(page);
    const sent = await capture(page);
    await failedItem(page, 'workflow-test', 'workflow_failed');
    await select(page, three);
    await choose(page, name);
    await press(ask(page), 'Run workflow');
    await expect.poll(() => sent.length).toBe(1);
    tell({
      type: 'bulk_operation_status',
      data: {
        task_id: 'workflow-test',
        status: 'failure',
        operation: 'run_workflow',
        error: 'One item failed.',
      },
    });
    const failed = notice(page, /workflow could not finish/);
    await failed.getByText('Details').click();
    await expect(failed).toContainText('The workflow failed for: \u2068Broken invoice\u2069');
  });

  test('uses the filters on the list and names each document', async ({ page }) => {
    await enable(page);
    const sent = await capture(page);
    await select(page, three);
    await choose(page, name);
    await expect(switchOf(page)).not.toBeChecked();
    await expect(ask(page)).toContainText('Changes to this workflow can affect documents still waiting.');
    await expect(ask(page).getByRole('combobox', { name: 'Workflow' })).toHaveValue('Letters of the bank');
    expect(sent).toEqual([]);
    await press(ask(page), 'Run workflow');
    await expect
      .poll(() => sent)
      .toEqual([
        {
          method: 'run_workflow',
          documents: three,
          from_webui: true,
          parameters: { workflow: 1, filter_documents: true },
        },
      ]);
  });

  test('uses the second choice and never submits a name still being typed', async ({ page }) => {
    await enable(page);
    await enable(page, 3);
    const sent = await capture(page);
    await select(page, [first]);
    await choose(page, name);
    const field = ask(page).getByRole('combobox', { name: 'Workflow' });
    await field.fill('Unknown');
    await field.press('Tab');
    await expect(ask(page).getByRole('button', { name: 'Run workflow' })).toBeDisabled();
    await field.fill('Clean');
    await page.getByRole('option', { name: 'Clean up' }).click();
    await switchOf(page).press('Space');
    await expect(switchOf(page)).toBeChecked();
    await expect(ask(page)).toContainText('every selected document');
    await press(ask(page), 'Run workflow');
    await expect.poll(() => sent).toMatchObject([{ parameters: { workflow: 3, filter_documents: false } }]);
  });

  test('starts with the filters off on one document and warns before trashing it', async ({ page }) => {
    await enable(page, 3);
    const sent = await capture(page);
    await page.goto(`documents/${first}/content`);
    await page.getByRole('button', { name: 'Actions', exact: true }).click();
    await inMenu(page, name).click();
    await expect(switchOf(page)).toBeChecked();
    await expect(ask(page)).toContainText('trash');
    await press(ask(page), 'Run workflow');
    await expect
      .poll(() => sent)
      .toEqual([
        {
          method: 'run_workflow',
          documents: [first],
          from_webui: true,
          parameters: { workflow: 3, filter_documents: false },
        },
      ]);
  });

  test('declines a document whose owner is somebody else', async ({ page }) => {
    await enable(page);
    const access = { view: { users: [1] }, change: { users: [1] } };
    await patch(page, second, { owner: 2, set_permissions: access });
    await asUser(page, {
      permissions: [...all, 'view_workflow'],
      ofServer: { workflow_parts: { triggers: [1, 2, 3, 5], actions: [1, 2, 6] } },
    });
    await select(page, three);
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, name)).toHaveAttribute('aria-disabled', 'true');
  });

  test('stops if somebody replaces the actions before confirmation', async ({ page }) => {
    await enable(page);
    const sent = await capture(page);
    await select(page, three);
    await choose(page, name);
    await expect(switchOf(page)).not.toBeChecked();
    const data = { actions: [{ type: 6 }] };
    expect((await page.request.patch('api/workflows/1/', { data })).ok()).toBe(true);
    await press(ask(page), 'Run workflow');
    await expect(ask(page)).toContainText('workflow has changed');
    expect(sent).toEqual([]);
  });
});

test.describe('deleting', () => {
  test('moves the whole list without one document to the trash, and one click brings all back', async ({
    page,
  }) => {
    const sent = requestsTo(page, 'delete');
    await selectAll(page, sixty);
    const kept = (await shownDocuments(page))[0] ?? 0;
    await page.locator(`[data-document="${kept}"]`).click(free);
    await choose(page, 'Delete …');
    await expect(deleting(page)).toHaveAccessibleName(/^Delete \W*59\W* documents\?$/);
    await expect(deleting(page)).toContainText('They go to the trash with all their versions.');
    await expect(deleting(page)).toContainText(/keeps a document for \W*30\W* days/);
    expect(sent).toEqual([]);
    await press(deleting(page), 'Move to the trash');
    const done = notice(page, /59\W* documents are in the trash/);
    await expect(done).toBeVisible();
    const gone = sixty.filter((id) => id !== kept);
    expect(await trash(page)).toEqual(gone);
    // Each one has its name in the request, so no other document can go away.
    expect(sent).toHaveLength(1);
    expect(sent[0]).toEqual({ documents: expect.arrayContaining(gone), from_webui: true });
    await expect.poll(() => shownDocuments(page)).toEqual([kept]);
    await expect(bar(page)).toHaveCount(0);
    await press(done, 'Undo');
    await expect(notice(page, /59\W* documents restored/)).toBeVisible();
    await expect(done).toHaveCount(0);
    expect(await trash(page)).toEqual([]);
    // Nothing is selected any more, also not what comes into the list now.
    await expect(documentCount(page)).toHaveText(/^\W*60\W* documents with these filters$/);
  });

  test('names a single document, and "Cancel" changes nothing', async ({ page }) => {
    await patch(page, second, { title: 'Old invoice' });
    await select(page, [second], three);
    await choose(page, 'Delete …');
    await expect(deleting(page)).toContainText('Old invoice');
    await expect(deleting(page)).toContainText('It goes to the trash with all its versions.');
    await press(deleting(page), 'Cancel');
    await expect(deleting(page)).toHaveCount(0);
    await expect(bar(page).getByRole('button', { name: 'Actions', exact: true })).toBeFocused();
    expect(await trash(page)).toEqual([]);
  });

  test('says when the server never empties the trash', async ({ page }) => {
    await page.route('**/api/ui_settings/', async (route) => {
      if (route.request().method() !== 'GET') return route.fallback();
      const answer = await (await route.fetch()).json();
      Object.assign(answer.settings, { trash_cleanup_enabled: false });
      await route.fulfill({ json: answer });
    });
    await select(page, [first]);
    await choose(page, 'Delete …');
    await expect(deleting(page)).toContainText('stays in the trash until somebody deletes it for good');
    await expect(deleting(page)).not.toContainText('days');
  });

  test('is not possible for a document of somebody else, and the menu says why', async ({ page }) => {
    const access = { view: { users: [1] }, change: { users: [1] } };
    await patch(page, second, { owner: 2, set_permissions: access });
    await asUser(page, { permissions: all });
    await select(page, three);
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, 'Delete …')).toHaveAttribute('aria-disabled', 'true');
    await expect(page.getByText(/Only the owner can delete it/)).toBeVisible();
    // Whoever may change a document may read it again.
    await expect(inMenu(page, 'Read again …')).not.toHaveAttribute('aria-disabled', 'true');
  });

  test('needs a right of its own', async ({ page }) => {
    await asUser(page, { permissions: all.filter((right) => right !== 'delete_document') });
    await select(page, three);
    await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(inMenu(page, 'Delete …')).toHaveAttribute('aria-disabled', 'true');
    await expect(page.getByText('You do not have the right to delete documents.')).toBeVisible();
  });

  test.describe('that the server refuses', () => {
    test.use({ expectedMessages: [/403/] });

    test('has the reason in the dialog, and works when it is sent again', async ({ page }) => {
      let isRefused = true;
      await page.route('**/api/documents/delete/', async (route) => {
        if (!isRefused) return route.continue();
        isRefused = false;
        await route.fulfill({ status: 403, json: { detail: 'Your rights do not allow this.' } });
      });
      await select(page, three);
      await choose(page, 'Delete …');
      await press(deleting(page), 'Move to the trash');
      await expect(deleting(page)).toContainText('Your rights do not allow this.');
      expect(await trash(page)).toEqual([]);
      await press(deleting(page), 'Move to the trash');
      await expect(notice(page, /3\W* documents are in the trash/)).toBeVisible();
      expect(await trash(page)).toEqual(three);
    });
  });

  test('of one document leaves the other one selected', async ({ page }) => {
    await select(page, [first, second], three);
    await page.request.delete(`api/documents/${second}/`);
    await expect(documentCount(page)).toHaveText(/^\W*1\W.*selected$/);
    await expect(page.locator(`[data-document="${first}"]`)).toHaveAttribute('aria-selected', 'true');
  });

  test.describe('after a change of somebody else', () => {
    test.use({ expectedMessages: [/400|409/] });

    test('asks again, without the document that is gone', async ({ page }) => {
      await patch(page, second, { title: 'Old invoice' });
      await select(page, three);
      await choose(page, 'Delete …');
      await expect(deleting(page)).toBeVisible();
      // The page does not hear of it before the click.
      await page.request.delete(`api/documents/${second}/`);
      await press(deleting(page), 'Move to the trash');
      await expect(deleting(page)).toHaveAccessibleName(/^Delete \W*2\W* documents\?$/);
      await expect(deleting(page)).toContainText(/Deleted or hidden from you: \W*Old invoice/);
      expect(await trash(page)).toEqual([second]);
      await press(deleting(page), 'Move to the trash');
      await expect(notice(page, /2\W* documents are in the trash/)).toBeVisible();
      expect(await trash(page)).toEqual(three);
    });

    test('names a document of another page of the list too', async ({ page }) => {
      await page.goto(listOf(sixty));
      await expect(page.locator('[data-document]')).toHaveCount(50);
      const [one = 0, two = 0] = await shownDocuments(page);
      await patch(page, one, { title: 'Old invoice' });
      for (const id of [one, two]) await page.locator(`[data-document="${id}"]`).click(free);
      await page.getByRole('button', { name: 'Next page' }).first().click();
      await expect(page.locator('[data-document]')).toHaveCount(10);
      await expect(documentCount(page)).toHaveText(/2.*selected$/);
      const titles = page.waitForResponse(/\/api\/documents\/\?.*fields=id%2Ctitle/);
      await choose(page, 'Delete …');
      await titles;
      await page.request.delete(`api/documents/${one}/`);
      await press(deleting(page), 'Move to the trash');
      await expect(deleting(page)).toContainText(/Deleted or hidden from you: \W*Old invoice/);
    });

    /** A list with the first three documents, all of them selected, and the open question. */
    async function ask(page: Page): Promise<number> {
      const name = `Old ${Math.random()}`;
      const { id: tag } = await (await page.request.post('api/tags/', { data: { name } })).json();
      for (const id of three) await patch(page, id, { tags: [tag], title: `Letter ${id}` });
      await patch(page, 104, { title: 'Contract' });
      await page.goto(`documents?tags__id__all=${tag}`);
      await expect(page.locator('[data-document]')).toHaveCount(3);
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await page.keyboard.press('a');
      await choose(page, 'Delete …');
      await expect(deleting(page).getByRole('button', { name: 'Move to the trash' })).toBeEnabled();
      return tag;
    }

    test('never deletes a document that has come into the list, also when the number is the same', async ({
      page,
    }) => {
      const sent = requestsTo(page, 'delete');
      const tag = await ask(page);
      await patch(page, second, { tags: [] });
      await patch(page, 104, { tags: [tag] });
      await press(deleting(page), 'Move to the trash');
      await expect(deleting(page)).toContainText(/New in the list: \W*Contract\W/);
      await expect(deleting(page)).toContainText(/No longer in the list: \W*Letter 102\W/);
      await expect(deleting(page)).toHaveAccessibleName(/^Delete \W*3\W* documents\?$/);
      expect(sent).toEqual([]);
      expect(await trash(page)).toEqual([]);
      // Now the user knows it.
      await press(deleting(page), 'Move to the trash');
      await expect(notice(page, /3\W* documents are in the trash/)).toBeVisible();
      expect(await trash(page)).toEqual([first, third, 104]);
    });

    test.describe('of a whole list', () => {
      test.use({ expectedMessages: [/Failed to load|Load failed|NetworkError|access control/] });

      /** One more document comes into the list. Nobody has selected it. */
      async function comes(page: Page, tag: number, count: RegExp): Promise<void> {
        await patch(page, 104, { tags: [tag] });
        await comeBack(page);
        await expect(page.locator('[data-document="104"]')).toBeVisible();
        await expect(page.locator('[data-document="104"]')).not.toHaveAttribute('aria-selected', 'true');
        await expect(documentCount(page)).toHaveText(count);
      }

      test('selects nothing that comes later, when the user closes the question at once', async ({
        page,
      }) => {
        const tag = await ask(page);
        let answer = () => {};
        const isFree = new Promise<void>((resolve) => {
          answer = resolve;
        });
        await page.route('**/api/documents/delete/', async (route) => {
          await isFree;
          await route.continue();
        });
        await press(deleting(page), 'Move to the trash');
        await page.keyboard.press('Escape');
        await expect(deleting(page)).toHaveCount(0);
        answer();
        await expect(notice(page, /3\W* documents are in the trash/)).toBeVisible();
        await comes(page, tag, /^\W*1\W* document with these filters$/);
        await expect(bar(page)).toHaveCount(0);
      });

      test('selects nothing that comes later, when the answer gets lost', async ({ page }) => {
        const tag = await ask(page);
        await page.route('**/api/documents/delete/', async (route) => {
          await route.fetch();
          await route.abort();
        });
        await press(deleting(page), 'Move to the trash');
        await expect(deleting(page)).toContainText('The server did not answer');
        await press(deleting(page), 'Cancel');
        await comes(page, tag, /^\W*1\W* document with these filters$/);
      });

      test('that takes only a part keeps the others selected, and nothing that comes later', async ({
        page,
      }) => {
        const tag = await ask(page);
        await page.route('**/api/documents/delete/', (route) =>
          route.continue({ postData: JSON.stringify({ documents: [first], from_webui: true }) }),
        );
        await press(deleting(page), 'Move to the trash');
        await expect(documentCount(page)).toHaveText(/^\W*2\W* of \W*2\W* selected$/);
        await comes(page, tag, /^\W*2\W* of \W*3\W* selected$/);
      });
    });

    test('in another tab leaves no whole list, so a later document is not selected', async ({ page }) => {
      const tag = await ask(page);
      await press(deleting(page), 'Cancel');
      await expect(documentCount(page)).toHaveText(/^\W*3\W* of \W*3\W* selected$/);
      for (const id of three) await page.request.delete(`api/documents/${id}/`);
      await comeBack(page);
      await expect(documentCount(page)).toHaveText(/^\W*0\W* documents with these filters$/);
      await patch(page, 104, { tags: [tag] });
      await comeBack(page);
      await expect(page.locator('[data-document="104"]')).toBeVisible();
      await expect(page.locator('[data-document="104"]')).not.toHaveAttribute('aria-selected', 'true');
      await expect(bar(page)).toHaveCount(0);
    });

    test('of single documents has the title in each notice, and one Undo waits for the other', async ({
      page,
    }) => {
      await patch(page, first, { title: 'Contract' });
      await patch(page, second, { title: 'Receipt' });
      await page.goto(listOf(three));
      for (const [id, title] of [
        [first, 'Contract'],
        [second, 'Receipt'],
      ] as const) {
        await page.locator(`[data-document="${id}"]`).click(free);
        await expect(documentCount(page)).toHaveText(/^\W*1\W.*selected$/);
        await choose(page, 'Delete …');
        await press(deleting(page), 'Move to the trash');
        await expect(notice(page, new RegExp(`^In the trash: \\W*${title}`))).toBeVisible();
      }
      let answer = () => {};
      const isFree = new Promise<void>((resolve) => {
        answer = resolve;
      });
      const sent: number[][] = [];
      await page.route('**/api/trash/restore/', async (route) => {
        sent.push(route.request().postDataJSON().documents);
        await isFree;
        await route.continue();
      });
      await page.getByRole('button', { name: /^Notifications/ }).click();
      const entry = (text: RegExp) =>
        page.getByRole('dialog', { name: 'Notifications' }).getByRole('listitem').filter({ hasText: text });
      await press(entry(/^In the trash: \W*Contract/), 'Undo');
      await expect(entry(/The trash is still busy/)).toBeVisible();
      await press(entry(/^In the trash: \W*Receipt/), 'Undo');
      await expect(entry(/The trash is still busy/)).toHaveCount(2);
      expect(sent).toEqual([[first]]);
      answer();
      await expect(entry(/^Restored: \W*Contract/)).toBeVisible();
      await expect(entry(/^Restored: \W*Receipt/).getByRole('link')).toHaveAttribute(
        'href',
        new RegExp(`/documents/${second}/details$`),
      );
      await expect(entry(/still busy|is restoring/)).toHaveCount(0);
      expect(sent).toEqual([[first], [second]]);
      expect(await trash(page)).toEqual([]);
    });

    test('is taken back for all others when one is not in the trash any more', async ({ page }) => {
      await select(page, three);
      await choose(page, 'Delete …');
      await press(deleting(page), 'Move to the trash');
      const done = notice(page, /3\W* documents are in the trash/);
      await expect(done).toBeVisible();
      await page.request.post('api/trash/', { data: { action: 'restore', documents: [second] } });
      await press(done, 'Undo');
      await expect(
        notice(page, /2\W* documents are back\. Not in the trash any more: \W*1\W*\./),
      ).toBeVisible();
      expect(await trash(page)).toEqual([]);
    });

    test('asks again when the list has another document', async ({ page }) => {
      await selectAll(page, sixty);
      await choose(page, 'Delete …');
      await expect(deleting(page)).toHaveAccessibleName(/60/);
      await expect(deleting(page).getByRole('button', { name: 'Move to the trash' })).toBeEnabled();
      await page.request.delete('api/documents/7/');
      await press(deleting(page), 'Move to the trash');
      await expect(deleting(page)).toHaveAccessibleName(/^Delete \W*59\W* documents\?$/);
      expect(await trash(page)).toEqual([7]);
    });
  });
});

test.describe('reading again', () => {
  const progress = (page: Page) => notice(page, /The server is reading documents again/);

  test('replaces the text of the whole list, and says how far it is', async ({ page }) => {
    const sent = requestsTo(page, 'reprocess');
    const ids = [...three, 104, 105, 106];
    const before = (await stored(page, first)).content;
    await selectAll(page, ids);
    await choose(page, 'Read again …');
    await expect(reading(page)).toHaveAccessibleName(/^Read \W*6\W* documents again\?$/);
    await expect(reading(page)).toContainText(
      'corrected by hand is replaced too. The history of the document',
    );
    await expect(reading(page)).toContainText('Nobody can stop this after it has begun.');
    await press(reading(page), 'Read again');
    await expect(progress(page)).toContainText(/[1-5]\W* of \W*6\W* are done/);
    // The number changes for hours, so a screen reader hears only some steps.
    await expect(progress(page).locator('[aria-live="off"]')).toContainText('are done');
    await expect(notice(page, /6\W* documents were read again/)).toBeVisible();
    await expect(progress(page)).toHaveCount(0);
    expect(sent).toEqual([{ documents: expect.arrayContaining(ids), from_webui: true }]);
    for (const id of ids) expect((await stored(page, id)).content).toContain('Read again: ');
    expect((await stored(page, first)).content).toBe(`Read again: ${before}`);
    await expect(documentCount(page)).toHaveText(/6.*selected$/);
  });

  test('names the documents that failed, with the reason', async ({ page }) => {
    await patch(page, second, { title: 'Unreadable' });
    await select(page, three);
    await choose(page, 'Read again …');
    await press(reading(page), 'Read again');
    const partly = notice(page, /1\W* of \W*3\W* documents could not be read again\. It stays as it was/);
    await partly.getByText('Details').click();
    await expect(partly).toContainText(/Unreadable\W*: The document stays as it was\. The file is damaged\./);
  });

  test('goes on when the notice is closed, and the bell still says how far it is', async ({ page }) => {
    // They need some seconds together.
    await selectAll(page, sixty.slice(0, 12));
    await choose(page, 'Read again …');
    await press(reading(page), 'Read again');
    await press(progress(page), 'Close');
    await page.getByRole('button', { name: /^Notifications/ }).click();
    const list = page.getByRole('dialog', { name: 'Notifications' });
    await expect(list).toContainText('The server is reading documents again');
    await expect(list).toContainText(/12\W* documents were read again/);
    await expect(list).not.toContainText('The server is reading documents again');
  });

  test('promises nothing to a user who may not see tasks', async ({ page }) => {
    await asUser(page, { permissions: all.filter((right) => right !== 'view_paperlesstask') });
    await select(page, three);
    await choose(page, 'Read again …');
    await press(reading(page), 'Read again');
    await expect(notice(page, /Depaper cannot say here when the last one is done/)).toBeVisible();
    await expect(progress(page)).toHaveCount(0);
  });

  test('of one document is on its page, and the new text is there without a reload', async ({ page }) => {
    await page.goto(`documents/${first}/content`);
    const field = page.getByRole('textbox', { name: 'Content' });
    await expect(field).toBeVisible();
    const before = await field.inputValue();
    await page.getByRole('button', { name: 'Actions', exact: true }).click();
    await inMenu(page, 'Read again …').click();
    await expect(reading(page)).toHaveAccessibleName(/^Read \W*1\W* document again\?$/);
    await expect(reading(page)).not.toContainText('Nobody can stop this');
    await press(reading(page), 'Read again');
    await expect(notice(page, /1\W* document was read again/)).toBeVisible();
    await expect(field).toHaveValue(`Read again: ${before}`);
  });

  test('does not take a text away that the user is changing', async ({ page }) => {
    await page.goto(`documents/${first}/content`);
    const field = page.getByRole('textbox', { name: 'Content' });
    await field.fill('My own text');
    await page.getByRole('button', { name: 'Actions', exact: true }).click();
    await inMenu(page, 'Read again …').click();
    await press(reading(page), 'Read again');
    await expect(notice(page, /1\W* document was read again/)).toBeVisible();
    await expect(field).toHaveValue('My own text');
    await page.getByRole('button', { name: 'Save', exact: true }).first().click();
    // The two texts are a question to the user, as after a save of somebody else.
    await expect(page.getByText(/somebody else/i).first()).toBeVisible();
    expect((await stored(page, first)).content).toContain('Read again: ');
  });

  test('is not there for somebody who may not change the document', async ({ page }) => {
    await asUser(page, { permissions: ['view_document'] });
    await page.goto(`documents/${first}/details`);
    await expect(page.getByRole('button', { name: 'Download' })).toBeVisible();
    await page.getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(page.getByRole('menuitem', { name: /Read again/ })).toHaveCount(0);
    await expect(page.getByRole('menuitem', { name: 'Find similar documents' })).toBeVisible();
  });
});

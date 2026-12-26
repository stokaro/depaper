import type { Locator, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, documentCount, expect, ownArchive, shownDocuments, test } from './test.ts';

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

async function choose(page: Page, name: 'Delete …' | 'Read again …'): Promise<void> {
  await bar(page).getByRole('button', { name: 'Actions', exact: true }).click();
  await inMenu(page, name).click();
}

test.beforeEach(({ page }) => ownArchive(page));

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

    test('asks again when the list has another document', async ({ page }) => {
      await selectAll(page, sixty);
      await choose(page, 'Delete …');
      await expect(deleting(page)).toHaveAccessibleName(/60/);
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
    await expect(notice(page, /6\W* documents were read again/)).toBeVisible();
    await expect(progress(page)).toHaveCount(0);
    expect(sent).toEqual([
      expect.objectContaining({ all: true, excluded_documents: [], expected_count: 6, from_webui: true }),
    ]);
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
    await expect(page.getByRole('button', { name: 'Actions', exact: true })).toHaveCount(0);
  });
});

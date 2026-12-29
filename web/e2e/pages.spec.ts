import type { Locator, Page, Route } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import {
  asUser,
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
const listOf = (ids: readonly number[]) => `documents?id__in=${ids.join()}`;
const sixty = Array.from({ length: 60 }, (_, index) => index + 1);
/** A place in a row or a card where no control is. */
const free = { position: { x: 3, y: 12 } };

const bar = (page: Page) => page.getByRole('region', { name: 'Change the selected documents' });
const actions = (page: Page) => bar(page).getByRole('button', { name: 'Actions', exact: true });
const inMenu = (page: Page, name: string) => page.getByRole('menuitem', { name });
const turning = (page: Page) => page.getByRole('dialog', { name: /^Turn the pages of/ });
const joining = (page: Page) => page.getByRole('dialog', { name: /^Join/ });
const press = (dialog: Locator, name: string) => dialog.getByRole('button', { name, exact: true }).click();
const rows = (page: Page) => joining(page).getByRole('row');
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });
const panel = (page: Page) => page.getByRole('region', { name: 'Import status' });
const box = (page: Page, name: RegExp) => joining(page).getByRole('checkbox', { name });
/** React Aria draws a label over the box. */
const tick = (page: Page, name: RegExp) => box(page, name).press('Space');
const removal = /^Move the old documents to the trash/;
const all = ['view_document', 'change_document', 'add_document', 'delete_document', 'view_paperlesstask'];

const stored = async (page: Page, id: number): Promise<Document> =>
  (await page.request.get(`api/documents/${id}/`)).json();
const patch = async (page: Page, id: number, data: object) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
/** Another file for the document. Its name says whether there is an archive version of it. */
async function newVersion(page: Page, id: number, name: string, mimeType: string): Promise<void> {
  const multipart = { document: { name, mimeType, buffer: Buffer.from('a') } };
  expect((await page.request.post(`api/documents/${id}/update_version/`, { multipart })).ok()).toBe(true);
}
const trash = async (page: Page): Promise<number[]> => {
  const { results } = await (await page.request.get('api/trash/?page_size=100')).json();
  return results.map(({ id }: Document) => id);
};
const joined = async (page: Page): Promise<Document[]> => {
  const { results } = await (await page.request.get('api/documents/?page_size=200')).json();
  return results.filter(({ id }: Document) => id > 30_000);
};

/** The bodies of the requests to `rotate/` or `merge/`. */
function requestsTo<Name extends 'rotate' | 'merge'>(page: Page, name: Name) {
  type Body = Schemas[Name extends 'rotate' ? 'RotateDocumentsRequest' : 'MergeDocumentsRequest'];
  const sent: Body[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith(`/api/documents/${name}/`)) sent.push(request.postDataJSON());
  });
  return sent;
}

/** Selects these documents one after the other. */
async function select(page: Page, ids: readonly number[], list = ids): Promise<void> {
  await page.goto(listOf(list));
  for (const id of ids) await page.locator(`[data-document="${id}"]`).click(free);
  await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${ids.length}\\W.*selected$`));
}

async function choose(page: Page, name: RegExp | string): Promise<void> {
  await actions(page).click();
  await page.getByRole('menuitem', { name }).click();
}

const open = {
  turn: (page: Page) => choose(page, /^Turn/),
  join: (page: Page) => choose(page, /^Join/),
};

test.beforeEach(({ page }) => ownArchive(page));

test('two of sixty documents are turned to the right, and stay selected', async ({ page }) => {
  const sent = requestsTo(page, 'rotate');
  await select(page, [2, 5], sixty.slice(0, 40));
  await open.turn(page);
  const dialog = turning(page);
  const confirm = dialog.getByRole('button', { name: 'Turn', exact: true });
  const picture = dialog.locator('img').locator('..');
  await expect(dialog).toHaveAccessibleName(/\W2\W* documents\?$/);
  await expect(dialog.getByRole('status')).toHaveText('Not turned yet');
  await expect(confirm).toBeDisabled();
  await press(dialog, 'Turn left');
  await expect(dialog.getByRole('status')).toHaveText('Turned left by 90 degrees');
  await expect(picture).toHaveCSS('rotate', '-90deg');
  await press(dialog, 'Turn right');
  // Back at the start, there is nothing to do.
  await expect(confirm).toBeDisabled();
  await press(dialog, 'Turn right');
  await expect(dialog.getByRole('status')).toHaveText('Turned right by 90 degrees');
  await expect(picture).toHaveCSS('rotate', '90deg');
  expect(sent).toEqual([]);
  await confirm.click();
  await expect(dialog).toHaveCount(0);
  await expect(notice(page, /pages of \W*2\W* documents are turned/)).toBeVisible();
  expect(sent).toEqual([{ documents: [2, 5], degrees: 90, from_webui: true }]);
  await expect.poll(async () => (await stored(page, 2)).versions.length).toBe(2);
  await expect(panel(page)).toContainText('2_rotated.pdf');
  await expect(documentCount(page)).toHaveText(/^\W*2\W.*selected$/);
});

test('the whole list without one is turned, but only as many as the user has seen', async ({ page }) => {
  // The list must not load again while the dialog is open.
  await withoutLiveConnection(page);
  for (const id of [first, second, third]) await patch(page, id, { tags: [4] });
  const sent = requestsTo(page, 'rotate');
  await page.goto('documents?tags__id__all=4');
  await expect(page.locator('[data-document]')).not.toHaveCount(0);
  const shown = await shownDocuments(page);
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: /^The whole list/ }).click();
  await page.locator(`[data-document="${first}"]`).click(free);
  await open.turn(page);
  await press(turning(page), 'Turn right');
  await press(turning(page), 'Turn right');
  await expect(turning(page).getByRole('button', { name: 'Turn', exact: true })).toBeEnabled();
  await patch(page, 104, { tags: [4], title: 'The newest one' });
  await press(turning(page), 'Turn');
  await expect(turning(page).getByText(/^Nothing has changed yet/)).toContainText(
    /New in the list: \W*The newest one/,
  );
  expect(sent).toEqual([]);
  // The choice is still there, and the new number is the question now.
  await expect(turning(page)).toHaveAccessibleName(new RegExp(`\\W${shown.length}\\W* documents\\?$`));
  await press(turning(page), 'Turn');
  await expect(turning(page)).toHaveCount(0);
  expect(sent).toHaveLength(1);
  expect(sent[0]?.degrees).toBe(180);
  expect(sent[0]?.documents?.toSorted()).toEqual([...shown.filter((id) => id !== first), 104].toSorted());
});

test('a file that is no PDF is left out, and the notice says which', async ({ page }) => {
  await patch(page, second, { title: 'Shopping list' });
  await newVersion(page, second, 'list.txt', 'text/plain');
  await select(page, [first, second]);
  await open.turn(page);
  await press(turning(page), 'Turn right');
  await press(turning(page), 'Turn');
  const done = notice(page, /pages of \W*1\W* document are turned/);
  await done.getByText('Details').click();
  await expect(done).toContainText('Left out, not a PDF file: \u2068Shopping list\u2069');
});

test.describe('the German notice about a failed document', () => {
  test.use({ locale: 'de-DE' });
  test('names the file and translates the reason', async ({ page }) => {
    await patch(page, third, { title: 'Locked' });
    await page.goto(listOf([first, third]));
    for (const id of [first, third]) await page.locator(`[data-document="${id}"]`).click(free);
    await page.getByRole('button', { name: /^Aktionen$/ }).click();
    await page.getByRole('menuitem', { name: /^Seiten drehen/ }).click();
    const dialog = page.getByRole('dialog');
    await press(dialog, 'Nach rechts drehen');
    await press(dialog, 'Drehen');
    const partly = notice(page, /^Nicht alle Dokumente wurden gedreht.*Locked/);
    await partly.getByText('Einzelheiten').click();
    await expect(partly).toContainText('Ausgelassen, mit einem Passwort geschützt: \u2068Locked\u2069');
    await expect(partly).not.toContainText('needs a password');
  });
});

test.describe('when a file has a password', () => {
  const unsure = {
    turn: /^The server has finished turning\. .*may have been left out\.$/,
    join: /^The server has finished joining\. .*before you delete the old ones.*may have been left out\.$/,
  };
  const counted = /has the pages of|are turned\. The archive/;
  const words = (page: Page, text: RegExp) => notice(page, counted).or(notice(page, text));

  test.beforeEach(({ page }) => patch(page, third, { title: 'Locked' }));

  const turnAll = async (page: Page, ids: readonly number[]) => {
    await select(page, ids);
    await open.turn(page);
    await press(turning(page), 'Turn right');
    await press(turning(page), 'Turn');
  };
  const joinAll = async (page: Page) => {
    await select(page, [first, second, third]);
    await open.join(page);
    await press(joining(page), 'Join');
  };

  test('the notice about a turn names it, and says that the others are turned', async ({ page }) => {
    await patch(page, second, { title: 'Shopping list' });
    await newVersion(page, second, 'list.txt', 'text/plain');
    await turnAll(page, [first, second, third]);
    const partly = notice(
      page,
      /^Not all documents were turned\. Depaper could not turn: \W*Locked, Shopping list/,
    );
    await partly.getByText('Details').click();
    await expect(partly).toContainText('Left out, protected with a password: \u2068Locked\u2069');
    await expect(partly).toContainText('Left out, not a PDF file: \u2068Shopping list\u2069');
    // The sentence of the server is always English, and has only numbers.
    await expect(partly).not.toContainText(/needs a password|More documents/);
    await expect.poll(async () => (await stored(page, first)).versions.length).toBe(2);
  });

  test('a turn of this file alone has failed, and the reason is there', async ({ page }) => {
    await turnAll(page, [third]);
    const failed = notice(page, /^Turning the pages of \W*1\W* document has failed/);
    await failed.getByText('Details').click();
    await expect(failed).toContainText('Left out, protected with a password: \u2068Locked\u2069');
  });

  test.describe('and the user may not see tasks', () => {
    test.beforeEach(({ page }) =>
      asUser(page, { permissions: all.filter((right) => right !== 'view_paperlesstask') }),
    );

    test('no notice says that all documents are in the new file', async ({ page }) => {
      await joinAll(page);
      await expect(words(page, unsure.join)).toHaveText(unsure.join);
      await page.getByRole('button', { name: /^Notifications/ }).click();
      await expect(page.getByRole('dialog', { name: 'Notifications' })).toContainText(
        'may have been left out',
      );
    });

    test('no notice says that all documents are turned', async ({ page }) => {
      // A text file is no failure for the server, so its sentence does not name it.
      await newVersion(page, second, 'list.txt', 'text/plain');
      await turnAll(page, [first, second]);
      await expect(words(page, unsure.turn)).toHaveText(unsure.turn);
      await turnAll(page, [first, second, third]);
      const partly = notice(
        page,
        /^Not all documents were turned\. Depaper could not turn: \W*Locked\W*Details/,
      );
      await partly.getByText('Details').click();
      await expect(partly).toContainText('More documents may have been left out.');
    });
  });

  test.describe('and the question about the task fails', () => {
    test.use({ expectedMessages: [/status of 502/] });

    test('Depaper asks again, and then the notice has the right number', async ({ page }) => {
      let attempts = 0;
      await page.route('**/api/tasks/?task_id=*', (route) => {
        attempts += 1;
        return attempts > 2 ? route.continue() : route.fulfill({ status: 502, body: 'Bad gateway' });
      });
      await joinAll(page);
      const done = notice(page, /has the pages of \W*2\W* documents/);
      const waits = notice(page, /^The server is joining \W*3\W* documents/);
      await expect(done.or(notice(page, unsure.join))).toContainText(/has the pages of \W*2\W* documents/, {
        timeout: 15_000,
      });
      expect(attempts).toBeGreaterThanOrEqual(3);
      await expect(waits).toHaveCount(0);
      await done.getByText('Details').click();
      await expect(done).toContainText('Left out, protected with a password: \u2068Locked\u2069');
    });

    test('without an answer for a long time, the notice has no number', async ({ page }) => {
      await page.route('**/api/tasks/?task_id=*', (route) =>
        route.fulfill({ status: 502, body: 'Bad gateway' }),
      );
      await joinAll(page);
      await expect(words(page, unsure.join)).toHaveText(unsure.join, { timeout: 30_000 });
    });
  });
});

test.describe('when the server refuses', () => {
  test.use({ expectedMessages: [/status of 400/] });

  test('a refused request leaves the dialog open, and can be sent again', async ({ page }) => {
    const sent = requestsTo(page, 'rotate');
    await page.route(
      '**/api/documents/rotate/',
      (route) => route.fulfill({ status: 400, json: { non_field_errors: ['Too many files wait.'] } }),
      { times: 1 },
    );
    await select(page, [first]);
    await open.turn(page);
    await press(turning(page), 'Turn left');
    await press(turning(page), 'Turn');
    await expect(turning(page).getByText('Too many files wait.')).toBeVisible();
    await press(turning(page), 'Turn');
    await expect(turning(page)).toHaveCount(0);
    await expect(notice(page, /are turned/)).toBeVisible();
    expect(sent.map(({ degrees }) => degrees)).toEqual([270, 270]);
  });
});

/** The server has done the work, and its answer does not arrive. */
const losses = [
  ['the connection is closed', (route: Route) => route.abort()],
  [
    // The gateway names a time, and it does not know what the server has done.
    'a gateway gives up',
    (route: Route) => route.fulfill({ status: 504, headers: { 'Retry-After': '5' }, body: 'Timeout' }),
  ],
] as const;

for (const [name, lose] of losses)
  test.describe(`when ${name} before the answer`, () => {
    test.use({
      expectedMessages: [
        /status of 504|Failed to load|Failed to fetch|Load failed|NetworkError|access control/,
      ],
    });

    test('the dialog says where to look, because a second try would do it twice', async ({ page }) => {
      await page.route(/\/api\/documents\/(rotate|merge)\/$/, async (route) => {
        await route.fetch();
        await lose(route);
      });
      await select(page, [first, second]);
      await open.turn(page);
      await press(turning(page), 'Turn right');
      await press(turning(page), 'Turn');
      await expect(turning(page)).toContainText('to see whether their pages are turned');
      await expect(turning(page)).toBeFocused();
      await press(turning(page), 'Cancel');
      await open.join(page);
      await press(joining(page), 'Join');
      await expect(joining(page)).toContainText('to see whether there is a new document');
      await press(joining(page), 'Cancel');
      await expect.poll(async () => (await joined(page)).length).toBe(1);
    });
  });

/** Goes there as a user of the keyboard does. A dialog has fewer places than this. */
async function tabTo(page: Page, target: Locator): Promise<void> {
  for (let step = 0; step < 20; step += 1) {
    await page.keyboard.press('Tab');
    if (await target.evaluate((element) => element === document.activeElement)) return;
  }
  throw new Error('Tab does not lead there');
}

test('two documents are joined with the keyboard only, in another order', async ({ page }) => {
  await patch(page, first, { correspondent: 3, title: 'Cover' });
  await patch(page, second, { title: 'Contract' });
  const pagesOf = async (id: number) => (await stored(page, id)).page_count ?? 0;
  const pages = (await pagesOf(first)) + (await pagesOf(second));
  const sent = requestsTo(page, 'merge');
  await select(page, [first, second]);
  await actions(page).focus();
  await page.keyboard.press('Enter');
  await inMenu(page, 'Join').press('Enter');
  await expect(rows(page)).toHaveText([/Cover/, /Contract/]);
  await expect(joining(page)).toBeFocused();
  const up = joining(page).getByRole('button', { name: /^Move \W*Contract\W* up$/ });
  // Tab leads into the list and through the buttons of a row, and an arrow to the next row.
  await page.keyboard.press('Tab');
  await expect(rows(page).first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(rows(page).nth(1)).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(up).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows(page)).toHaveText([/Contract/, /Cover/]);
  await expect(joining(page).getByRole('status')).toHaveText(/Contract\W* is number \W*1\W* of \W*2\W* now/);
  // The keyboard goes on where it was, also at the end of the way.
  await expect(up).toBeFocused();
  await expect(up).toBeDisabled();
  await tabTo(page, joining(page).getByRole('button', { name: /Take the fields from$/ }));
  await page.keyboard.press('Enter');
  const cover = page.getByRole('option', { name: /Cover/ });
  await expect(cover).toBeVisible();
  await expect(async () => {
    await page.keyboard.press('ArrowDown');
    await expect(cover).toBeFocused({ timeout: 200 });
  }).toPass();
  await page.keyboard.press('Enter');
  await expect(cover).toHaveCount(0);
  await tabTo(page, joining(page).getByRole('button', { name: 'Join', exact: true }));
  await page.keyboard.press('Enter');
  await expect(joining(page)).toHaveCount(0);
  await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  expect(sent).toEqual([
    {
      documents: [second, first],
      metadata_document_id: first,
      archive_fallback: false,
      delete_originals: false,
      from_webui: true,
    },
  ]);
  await expect.poll(async () => (await joined(page)).length).toBe(1);
  const [result] = await joined(page);
  expect(result).toMatchObject({ title: 'Cover (merged)', correspondent: 3, page_count: pages });
  // Both old documents are still there.
  expect(await trash(page)).not.toContain(first);
  expect((await stored(page, second)).deleted_at).toBeNull();
});

test('the order of the selection is the order of the pages, and a row can be dragged', async ({ page }) => {
  for (const [id, title] of [
    [first, 'One'],
    [second, 'Two'],
    [third, 'Three'],
  ] as const)
    await patch(page, id, { title });
  const sent = requestsTo(page, 'merge');
  await select(page, [third, first, second]);
  await open.join(page);
  await expect(rows(page)).toHaveText([/Three/, /One/, /Two/]);
  // The whole row can be dragged. Its handle is a button for the keyboard and for screen readers.
  // WebKit needs more than one step above the target.
  const [from, to] = [await rows(page).first().boundingBox(), await rows(page).nth(2).boundingBox()];
  if (!from || !to) throw new Error('The rows are not there');
  await page.mouse.move(from.x + 12, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(to.x + 40, to.y + to.height / 2, { steps: 10 });
  // The line below the last row says where the drop goes.
  await expect(async () => {
    await page.mouse.move(to.x + 40, to.y + to.height - 4, { steps: 3 });
    const line = joining(page).locator(`[data-key="${second}"] ~ [data-drop-target]`);
    await expect(line).toBeAttached({ timeout: 200 });
  }).toPass();
  await page.mouse.up();
  await expect(rows(page)).toHaveText([/One/, /Two/, /Three/]);
  // After a drag, WebKit on Linux does not report the next press of the pointer. So the first click is no use.
  await joining(page).getByRole('heading').click();
  await press(joining(page), 'Join');
  await expect(joining(page)).toHaveCount(0);
  expect(sent[0]?.documents).toEqual([first, second, third]);
  expect(sent[0]?.metadata_document_id).toBeNull();
});

test('documents of another page of the list are in the dialog too', async ({ page }) => {
  await page.goto(listOf(sixty));
  await expect(page.locator('[data-document]')).toHaveCount(50);
  const [one] = await shownDocuments(page);
  await page.locator(`[data-document="${one}"]`).click(free);
  await page.getByRole('button', { name: 'Next page' }).first().click();
  await expect(page.locator('[data-document]')).toHaveCount(10);
  const [other] = await shownDocuments(page);
  await page.locator(`[data-document="${other}"]`).click(free);
  await open.join(page);
  await expect(rows(page)).toHaveCount(2);
});

test('the old documents go to the trash, but not if the work fails', async ({ page }) => {
  await patch(page, first, { title: 'Broken' });
  await select(page, [first, second]);
  await open.join(page);
  await tick(page, removal);
  await press(joining(page), 'Join');
  const failed = notice(page, /^Joining \W*2\W* documents has failed\. The old ones stay\./);
  await failed.getByText('Details').click();
  await expect(failed).toContainText('The disk is full.');
  await failed.getByRole('button', { name: 'Close' }).click();
  expect(await trash(page)).not.toContain(first);
  await patch(page, first, { title: 'Repaired' });
  await open.join(page);
  // Each dialog begins without it.
  await expect(box(page, removal)).not.toBeChecked();
  await tick(page, removal);
  await press(joining(page), 'Join');
  await expect.poll(() => trash(page)).toEqual(expect.arrayContaining([first, second]));
  await expect(page.locator(`[data-document="${first}"]`)).toHaveCount(0);
});

test('old documents that stay after all have a notice with the reason', async ({ page }) => {
  await patch(page, first, { title: 'Slow' });
  await patch(page, second, { title: 'Letter' });
  await select(page, [first, second]);
  await open.join(page);
  await tick(page, removal);
  await press(joining(page), 'Join');
  // The joined file is there, and the archive is still adding it.
  await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  await newVersion(page, first, 'new.pdf', 'application/pdf');
  const name = `slow_${first}_${second}_merged.pdf`;
  const kept = notice(page, /is in the archive, but the old documents are still there too/);
  await expect(kept).toContainText(name);
  await kept.getByText('Details').click();
  await expect(kept).toContainText(/Slow\W*: It has got another version in the meantime/);
  await expect(kept).toContainText(/Letter\W*: It stays because another one/);
  await panel(page).getByText('The old documents are still there').click();
  await expect(panel(page)).toContainText(/Slow\W*: It has got another version/);
  expect(await trash(page)).not.toContain(second);
});

test('a file that is no PDF takes part only with its archive version', async ({ page }) => {
  await patch(page, first, { title: 'Memo' });
  await newVersion(page, first, 'archived.txt', 'text/plain');
  await newVersion(page, second, 'plain.txt', 'text/plain');
  const sent = requestsTo(page, 'merge');
  await select(page, [first, second, third]);
  await open.join(page);
  await expect(rows(page).nth(0)).toContainText('It is left out');
  await expect(rows(page).nth(1)).toContainText('It is left out');
  await expect(joining(page).getByText('Fewer than two of these documents can take part.')).toBeVisible();
  const confirm = joining(page).getByRole('button', { name: 'Join', exact: true });
  await expect(confirm).toBeDisabled();
  await tick(page, /^Use the archive version/);
  await expect(rows(page).nth(0)).toContainText('Takes part with its archive version');
  await expect(rows(page).nth(1)).toContainText('It is left out');
  await confirm.click();
  await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  expect(sent[0]?.archive_fallback).toBe(true);
});

const shared = { view: { users: [1], groups: [] }, change: { users: [1], groups: [] } };

test('combine as versions keeps the chosen fields and puts the files in the requested order', async ({
  page,
}) => {
  for (const [id, title] of [
    [first, 'Invoice final'],
    [second, 'Invoice original'],
    [third, 'Invoice draft'],
  ] as const) {
    await patch(page, id, { title });
  }
  await select(page, [first, second, third]);
  await choose(page, 'Combine as versions');
  const dialog = page.getByRole('dialog', { name: /Combine as versions/ });
  await expect(dialog).toContainText('cannot undo');
  await dialog.getByRole('button', { name: /Keep the fields of/ }).click();
  await page.getByRole('option', { name: /Invoice original/ }).click();
  await expect(dialog.getByRole('row')).toHaveText([/Invoice final/, /Invoice draft/]);
  await dialog.getByRole('button', { name: /^Move .*Invoice draft.* up$/ }).click();
  await expect(dialog.getByRole('row')).toHaveText([/Invoice draft/, /Invoice final/]);
  const sent = page.waitForRequest(/\/api\/documents\/merge_as_versions\/$/);
  await press(dialog, 'Combine');
  expect((await sent).postDataJSON()).toEqual({
    documents: [second, third, first],
    root_document_id: second,
    from_webui: true,
  });
  await expect(notice(page, /combined as versions/)).toBeVisible();
  await expect(page.locator('[data-document]')).toHaveCount(1);
  const root = await stored(page, second);
  expect(root.title).toBe('Invoice original');
  // The API returns the current file first.
  expect(root.versions.map((file) => file.id)).toEqual([first, third, second]);
});

test('combine as versions distinguishes documents with the same title and date', async ({ page }) => {
  for (const id of [first, second, third]) await patch(page, id, { title: 'Invoice', created: '2025-03-14' });
  await select(page, [first, second, third]);
  await choose(page, 'Combine as versions');
  const dialog = page.getByRole('dialog', { name: /Combine as versions/ });
  await dialog.getByRole('button', { name: /Keep the fields of/ }).click();
  await page.getByRole('option', { name: /102.*Invoice/ }).click({ timeout: 2700 });
  await expect(dialog.getByRole('row')).toHaveText([/101.*Invoice/, /103.*Invoice/]);
  await dialog.getByRole('button', { name: /Move .*103.*Invoice.* up/ }).click();
  const sent = page.waitForRequest(/\/api\/documents\/merge_as_versions\/$/);
  await press(dialog, 'Combine');
  expect((await sent).postDataJSON()).toEqual({
    documents: [second, third, first],
    root_document_id: second,
    from_webui: true,
  });
});

test('combine as versions reports a failed task and leaves both documents in the list', async ({ page }) => {
  const tell = await messages(page);
  const task_id = 'e7d4be6c-3e94-4f79-8bcc-5ae264306475';
  await page.route('**/api/documents/merge_as_versions/', (route) =>
    route.fulfill({ json: { task_id, result: 'OK' } }),
  );
  await select(page, [first, second]);
  await choose(page, 'Combine as versions');
  const dialog = page.getByRole('dialog', { name: /Combine as versions/ });
  await press(dialog, 'Combine');
  await expect(dialog).toHaveCount(0);
  tell({
    type: 'bulk_operation_status',
    data: {
      task_id,
      status: 'failure',
      operation: 'merge_as_versions',
      error: 'The document has another version.',
    },
  });
  await expect(notice(page, /could not combine/)).toBeVisible();
  await expect(page.locator('[data-document]')).toHaveCount(2);
});

test.describe('combine as versions and return to an old address', () => {
  test.use({ expectedMessages: [/Failed to load resource.*404.*documents\/102\//] });
  test('Back follows a recently opened document to the remaining one', async ({ page }) => {
    await page.goto(listOf([first, second]));
    await page.locator('[data-document="102"]').getByRole('link').first().click();
    await expect(page).toHaveURL(/\/documents\/102\//);
    await expect(page.getByRole('button', { name: /File versions/ })).toBeVisible();
    await page.getByRole('button', { name: 'Back to the list' }).click();
    for (const id of [first, second]) await page.locator(`[data-document="${id}"]`).click(free);
    await choose(page, 'Combine as versions');
    await press(page.getByRole('dialog', { name: /Combine as versions/ }), 'Combine');
    await expect(notice(page, /combined as versions/)).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL(/\/documents\/101\//);
  });
});

test('combine as versions refuses a whole filter, a shared document and a reader without delete rights', async ({
  page,
}) => {
  await patch(page, second, { owner: 2, set_permissions: shared });
  await asUser(page, { permissions: all });
  await select(page, [first, second]);
  const item = inMenu(page, 'Combine as versions');
  await actions(page).click();
  await expect(item).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: /^The whole list/ }).click();
  await actions(page).click();
  await expect(item).toHaveAttribute('aria-disabled', 'true');
  await asUser(page, { permissions: all.filter((right) => right !== 'delete_document') });
  await select(page, [first, third]);
  await actions(page).click();
  await expect(item).toHaveAttribute('aria-disabled', 'true');
});

test.describe('for documents of somebody else', () => {
  test.use({ expectedMessages: [/status of 403/] });

  test('the pages are not turned, and nothing is deleted', async ({ page }) => {
    await patch(page, second, { owner: 2, set_permissions: shared });
    await asUser(page, { permissions: all });
    await select(page, [first, second]);
    await actions(page).click();
    await expect(page.getByText(/Only the owner can turn its pages/)).toBeVisible();
    await expect(inMenu(page, 'Turn')).toHaveAttribute('aria-disabled', 'true');
    await inMenu(page, 'Join').click();
    await expect(box(page, removal)).toHaveAttribute('aria-readonly', 'true');
    await expect(joining(page).getByText(/belongs to somebody else, so the old ones stay/)).toBeVisible();
    const data = { documents: [first, second], delete_originals: true };
    expect((await page.request.post('api/documents/merge/', { data })).status()).toBe(403);
    // Without deleting, a shared right to change is enough.
    await press(joining(page), 'Join');
    await expect(notice(page, /has the pages of \W*2\W* documents/)).toBeVisible();
  });
});

test('a join needs two documents, one by one, and the right to add', async ({ page }) => {
  await select(page, [first], [first, second]);
  await actions(page).click();
  await expect(page.getByText('Select at least two documents to join them.')).toBeVisible();
  await expect(inMenu(page, 'Join')).toHaveAttribute('aria-disabled', 'true');
  await expect(inMenu(page, 'Turn')).not.toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: /^The whole list/ }).click();
  await actions(page).click();
  await expect(page.getByText(/^To join documents, select them one by one/)).toBeVisible();
  await asUser(page, { permissions: all.filter((right) => right !== 'add_document') });
  await select(page, [first, second]);
  await actions(page).click();
  await expect(page.getByText('You need the right to add documents to join some.')).toBeVisible();
});

test('more documents than the server takes at once are refused before the dialog', async ({ page }) => {
  await page.context().clearCookies({ name: 'test_archive' });
  await page.goto('documents');
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: /^The whole list/ }).click();
  await actions(page).click();
  await expect(page.getByText(/^Depaper can turn \W*10,000\W* documents at once/)).toBeVisible();
  await expect(inMenu(page, 'Turn')).toHaveAttribute('aria-disabled', 'true');
});

test.describe('when somebody deletes a document', () => {
  test.use({ expectedMessages: [/status of 400/] });

  test('the open dialog names it, and the others are turned', async ({ page }) => {
    await patch(page, second, { title: 'Shopping list' });
    const sent = requestsTo(page, 'rotate');
    await select(page, [first, second, third]);
    await open.turn(page);
    await press(turning(page), 'Turn right');
    expect((await page.request.delete(`api/documents/${second}/`)).ok()).toBe(true);
    await press(turning(page), 'Turn');
    await expect(turning(page)).toContainText(
      /another number of documents: \W*2\W*\. .* Deleted or hidden from you: \W*Shopping list/,
    );
    await expect(turning(page)).toHaveAccessibleName(/^Turn the pages of \W*2\W* documents/);
    await expect(turning(page).getByRole('alert')).toHaveCount(0);
    await press(turning(page), 'Turn');
    await expect(notice(page, /pages of \W*2\W* documents are turned/)).toBeVisible();
    expect(sent.map(({ documents }) => documents)).toEqual([
      [first, second, third],
      [first, third],
    ]);
  });
});

for (const [locale, words] of Object.entries({
  'en-US': {
    actions: /^Actions$/,
    join: /^Join/,
    archive: /^Use the archive version/,
    remove: /^Move the old documents/,
    warning: /only the archive version of \W*1\W* file\. Its original goes to the trash\./,
  },
  'de-DE': {
    actions: /^Aktionen$/,
    join: /zusammenfügen/i,
    archive: /die Archivversion verwenden/,
    remove: /in den Papierkorb legen/,
    warning: /nur die Archivversion von \W*1\W* Datei\. Ihr Original kommt in den Papierkorb\./,
  },
}))
  test.describe(`a scan that takes part with its archive version (${locale})`, () => {
    test.use({ locale });

    test('goes to the trash itself, and the dialog says so before', async ({ page }) => {
      await newVersion(page, first, 'archived.txt', 'text/plain');
      await page.goto(listOf([first, second, third]));
      for (const id of [first, second, third]) await page.locator(`[data-document="${id}"]`).click(free);
      await page.getByRole('button', { name: words.actions }).click();
      await page.getByRole('menuitem', { name: words.join }).click();
      const dialog = page.getByRole('dialog');
      const warning = dialog.getByText(words.warning);
      const boxes = [words.archive, words.remove].map((name) => dialog.getByRole('checkbox', { name }));
      const [archive, trash] = boxes;
      // Only both together lose the original, and not the archive version or the trash alone.
      await archive?.press('Space');
      await expect(archive ?? dialog).toBeChecked();
      await expect(warning).toHaveCount(0);
      await trash?.press('Space');
      await expect(warning).toBeVisible();
      await archive?.press('Space');
      await expect(trash ?? dialog).toBeChecked();
      await expect(warning).toHaveCount(0);
      await expect(dialog.getByText(/\b0\b/)).toHaveCount(0);
    });
  });

test.describe('a server that does not say which documents are in the list', () => {
  test.use({ expectedMessages: [/Failed to load|Load failed|NetworkError|access control|aborted/i] });

  test('changes nothing, and the dialog says so', async ({ page }) => {
    // The page waits 20 seconds for the answer.
    test.slow();
    const sent = requestsTo(page, 'rotate');
    await page.goto(listOf(sixty));
    await expect(page.locator('[data-document]')).toHaveCount(50);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('a');
    await expect(documentCount(page)).toHaveText(/60.*selected$/);
    let isSilent = true;
    // The numbers of all documents, and the short question whether the list is still the same.
    await page.route(/\/api\/documents\/\?.*fields=id(?:%2C|,)?(?:modified)?$/, async (route) => {
      if (!isSilent) await route.continue();
    });
    await actions(page).click();
    await inMenu(page, 'Turn').click();
    const turn = turning(page).getByRole('button', { name: 'Turn', exact: true });
    // The slow list notice moves the turn controls when it appears.
    await expect(turning(page)).toContainText('Depaper is looking which documents are in the list.');
    await press(turning(page), 'Turn right');
    const angle = turning(page).getByRole('status').filter({ hasText: 'Turned' });
    await expect(angle).toHaveText('Turned right by 90 degrees');
    await expect(turn).toBeDisabled();
    const words = turning(page).getByText(/Nothing has changed yet, because the server did not say in time/);
    await expect(words).toBeVisible({ timeout: 40_000 });
    isSilent = false;
    await press(turning(page), 'Try again');
    await expect(turn).toBeEnabled();
    await expect(angle).toHaveText('Turned right by 90 degrees');
    await expect(words).toHaveCount(0);
    // The page asks once more at the click, and that can fail too.
    isSilent = true;
    await turn.click();
    await expect(words).toBeVisible({ timeout: 40_000 });
    await expect(turning(page)).not.toContainText('did not answer');
    expect(sent).toEqual([]);
    isSilent = false;
    await turn.click();
    await expect(notice(page, /pages of \W*60\W* documents are turned/)).toBeVisible();
    expect(sent).toHaveLength(1);
  });
});

test.describe('in a window of 320 pixels', () => {
  test.use({ viewport: { width: 320, height: 568 } });

  test('a long title has three lines, and the buttons of its row are in sight', async ({ page }) => {
    const long = 'Contract about the delivery of furniture for the office '.repeat(3).slice(0, 127);
    for (const id of [first, second, third]) await patch(page, id, { title: long });
    await page.goto(listOf([first, second, third]));
    for (const id of [first, second, third]) await page.locator(`[data-document="${id}"]`).click(free);
    await bar(page).getByRole('button', { name: 'Change', exact: true }).click();
    await page.getByRole('menuitem', { name: /^Join/ }).click();
    const row = rows(page).nth(0);
    await row.scrollIntoViewIfNeeded();
    for (const name of [/ up$/, / down$/])
      await expect(row.getByRole('button', { name })).toBeInViewport({ ratio: 1 });
    const { height = 0 } = (await row.boundingBox()) ?? {};
    // Three lines, and the space around them.
    expect(height).toBeLessThan(90);
    // A screen reader reads the whole title.
    await expect(row).toHaveAccessibleName(long);
  });
});

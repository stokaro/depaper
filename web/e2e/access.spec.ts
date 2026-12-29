import type { APIRequestContext, Page } from '@playwright/test';
import { asUser, comeBack, expect, ownArchive, ownDocument, requestsOf, sentChanges, test } from './test.ts';

const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const button = (page: Page) => page.getByRole('button', { name: 'Owner and access' });
const dialog = (page: Page) => page.getByRole('dialog', { name: /^Owner and access/ });
/** One of the two groups of fields: who may see it, and who may change it. */
const part = (page: Page, name: 'see' | 'change') =>
  dialog(page).getByRole('group', { name: `Who may ${name} it` });
const chosen = (page: Page, way: 'see' | 'change', name: 'Users' | 'Groups') =>
  part(page, way).getByRole('grid', { name }).getByRole('row');
const owner = (page: Page) => dialog(page).getByRole('combobox', { name: 'Owner' });
const save = (page: Page) => dialog(page).getByRole('button', { name: 'Save', exact: true });
const isSaved = (page: Page) => expect(page.getByText(/^Access saved: /)).toBeVisible();

const change = async (request: APIRequestContext, id: number, data: object) =>
  expect((await request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
const stored = async (request: APIRequestContext, id: number) =>
  (await request.get(`api/documents/${id}/?full_perms=true`)).json();

async function open(page: Page, id: number): Promise<unknown[]> {
  const changes = sentChanges(page);
  await page.goto(`documents/${id}/details`);
  await button(page).click();
  await expect(owner(page)).toBeVisible();
  return changes;
}

const everything = ['view', 'change', 'delete'].map((action) => `${action}_document`);
const lists = ['view_uisettings', 'view_user', 'view_group'];

test.describe('the owner and the access of a document', () => {
  test('stay open after a click beside the dialog, and only then', async ({ page }) => {
    await open(page, 12);
    await owner(page).fill('ber');
    await page.mouse.click(4, 4);
    await expect(owner(page)).toHaveValue('ber');
    await expect(owner(page)).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await expect(button(page)).toBeFocused();

    // A dialog without entries closes as before.
    await page.keyboard.press('?');
    const keys = page.getByRole('dialog', { name: 'Keyboard' });
    await expect(keys).toBeVisible();
    await page.mouse.click(4, 4);
    await expect(keys).toHaveCount(0);
  });

  test('are shown and changed', async ({ page, request }) => {
    const id = ownDocument(226);
    await change(request, id, {
      title: 'Letter to the neighbors',
      owner: 1,
      set_permissions: { view: { users: [2], groups: [] }, change: { users: [], groups: [1] } },
    });
    const changes = await open(page, id);
    await expect(dialog(page)).toHaveAccessibleName(/Letter to the neighbors/);
    await expect(owner(page)).toHaveValue('Anna Example');
    await expect(chosen(page, 'see', 'Users')).toHaveText(['bert']);
    await expect(chosen(page, 'change', 'Groups')).toHaveText(['Accounting']);
    await expect(part(page, 'change')).toContainText('Whoever may change it may also see it.');
    await part(page, 'see').getByRole('combobox', { name: 'Groups' }).fill('fam');
    await page.keyboard.press('Enter');
    await chosen(page, 'change', 'Groups').getByRole('button', { name: 'Remove' }).click();
    await save(page).click();
    await isSaved(page);
    await expect(dialog(page)).toHaveCount(0);
    await expect(button(page)).toBeFocused();
    // The request has only what the user has changed.
    expect(changes).toEqual([{ set_permissions: { view: { groups: [2] }, change: { groups: [] } } }]);
    expect((await stored(request, id)).permissions).toEqual({
      view: { users: [2], groups: [2] },
      change: { users: [], groups: [] },
    });
  });

  test('say what a document without an owner means', async ({ page, request }) => {
    const id = ownDocument(227);
    await change(request, id, { owner: 1 });
    await open(page, id);
    const meaning = /Without an owner, everybody with the right/;
    await expect(dialog(page).getByText(meaning)).toHaveCount(0);
    await dialog(page)
      .getByRole('button', { name: /^Empty the field: \W*Owner/ })
      .click();
    await expect(owner(page)).toHaveAccessibleDescription(meaning);
    await save(page).click();
    await isSaved(page);
    expect((await stored(request, id)).owner).toBeNull();
  });

  test('keep who the user cannot see', async ({ page, request }) => {
    const id = ownDocument(228);
    await change(request, id, {
      owner: 1,
      set_permissions: { view: { users: [2], groups: [1, 2] }, change: { users: [2], groups: [] } },
    });
    await asUser(page, { permissions: ['view_uisettings', 'view_group', ...everything] });
    const changes = await open(page, id);
    await expect(dialog(page).getByText('You may not see the list of users.')).toBeVisible();
    await expect(owner(page)).toHaveValue('Anna Example');
    await expect(chosen(page, 'see', 'Users')).toHaveText([/1\W* unknown user/]);
    await expect(part(page, 'see').getByRole('combobox', { name: 'Users' })).toHaveAttribute('readonly');
    await chosen(page, 'see', 'Groups')
      .filter({ hasText: 'Family' })
      .getByRole('button', { name: 'Remove' })
      .click();
    await save(page).click();
    await isSaved(page);
    expect(changes).toEqual([{ set_permissions: { view: { groups: [1] } } }]);
    expect((await stored(request, id)).permissions).toEqual({
      view: { users: [2], groups: [1] },
      change: { users: [2], groups: [] },
    });
  });

  for (const { when, isLoaded, number } of [
    { when: 'that the page has not heard of', isLoaded: false, number: 229 },
    { when: 'that the page has loaded before', isLoaded: true, number: 275 },
  ])
    test(`are merged with changes of somebody else ${when}, and another owner is a question`, async ({
      page,
      request,
    }) => {
      const id = ownDocument(number);
      await change(request, id, {
        owner: 1,
        set_permissions: { view: { users: [], groups: [1] }, change: { users: [], groups: [] } },
      });
      const changes = await open(page, id);
      await dialog(page)
        .getByRole('button', { name: /^Empty the field: \W*Owner/ })
        .click();
      await part(page, 'see').getByRole('combobox', { name: 'Users' }).fill('bert');
      await page.keyboard.press('Enter');
      await change(request, id, { owner: 2, set_permissions: { view: { groups: [2] } } });
      if (isLoaded) {
        const loaded = page.waitForResponse((one) => one.url().includes(`/api/documents/${id}/`));
        await comeBack(page);
        await loaded;
      }
      await save(page).click();
      const question = dialog(page)
        .getByRole('alert')
        .filter({ hasText: /set another owner: \W*bert/ });
      await expect(question).toBeVisible();
      await expect(chosen(page, 'see', 'Groups')).toHaveText(['Family']);
      expect(changes).toEqual([]);
      await question.getByRole('button', { name: 'Keep my entry' }).click();
      await save(page).click();
      await isSaved(page);
      expect(changes).toEqual([{ owner: null, set_permissions: { view: { users: [2] } } }]);
      expect((await stored(request, id)).permissions.view).toEqual({ users: [2], groups: [2] });
    });

  for (const isPrivate of [false, true])
    test(`have ${isPrivate ? 'no names for people that the user may not see, and ask once' : 'the names of people who are newer than the page'}`, async ({
      page,
    }) => {
      await ownArchive(page);
      const id = 101;
      await change(page.request, id, { owner: 1 });
      let isNew = false;
      const asked = { users: 0, groups: 0 };
      for (const kind of ['users', 'groups'] as const)
        await page.route(`**/api/${kind}/*`, async (route) => {
          asked[kind] += 1;
          const answer = await (await route.fetch()).json();
          const results = answer.results.filter((one: { id: number }) => isNew || one.id !== 2);
          await route.fulfill({ json: { ...answer, count: results.length, results } });
        });
      await open(page, id);
      await dialog(page)
        .getByRole('button', { name: /^Empty the field: \W*Owner/ })
        .click();
      isNew = !isPrivate;
      const before = { ...asked };
      const set_permissions = { view: { users: [2], groups: [2] } };
      await change(page.request, id, { owner: 2, set_permissions });
      await save(page).click();
      const question = dialog(page).getByRole('alert').filter({ hasText: 'set another owner' });
      await expect(question).toContainText(isPrivate ? 'Private' : 'bert');
      await expect(chosen(page, 'see', 'Users')).toHaveText([isPrivate ? /unknown user$/ : 'bert']);
      await expect(chosen(page, 'see', 'Groups')).toHaveText([isPrivate ? /unknown group$/ : 'Family']);
      await page.waitForTimeout(1000);
      expect(asked).toEqual({ users: before.users + 1, groups: before.groups + 1 });
    });

  test('find people by their user names too', async ({ page }) => {
    await open(page, ownDocument(253));
    const users = part(page, 'see').getByRole('combobox', { name: 'Users' });
    // Only the user name has this word, and the list shows it beside the full name.
    await users.fill('office');
    await expect(page.getByRole('option')).toHaveText(['Clara Birch office']);
    await page.keyboard.press('Enter');
    await expect(chosen(page, 'see', 'Users')).toHaveText(['Clara Birch']);
    await owner(page).fill('office');
    await page.keyboard.press('Enter');
    await expect(owner(page)).toHaveValue('Clara Birch');
  });

  test('are merged also when the answer is faster than the dialog', async ({ page, request }) => {
    const id = ownDocument(272);
    // The change goes with a request that holds the page, so nothing is drawn until the answer is there.
    await page.addInitScript(() => {
      const { fetch: send, Request: Original } = window;
      const bodies = new WeakMap<Request, string>();
      window.Request = class extends Original {
        constructor(input: RequestInfo | URL, init?: RequestInit) {
          super(input, init);
          if (typeof init?.body === 'string') bodies.set(this, init.body);
        }
      };
      window.fetch = (input, init) => {
        if (!(input instanceof Original && input.method === 'PATCH')) return send(input, init);
        const change = new XMLHttpRequest();
        change.open('PATCH', input.url, false);
        input.headers.forEach((value, name) => {
          change.setRequestHeader(name, value);
        });
        change.send(bodies.get(input));
        const { status, responseText: text } = change;
        const headers = { 'Content-Type': change.getResponseHeader('Content-Type') ?? '' };
        const parts = { text: async () => text, json: async () => JSON.parse(text) };
        return Promise.resolve(Object.assign(new Response(text, { status, headers }), parts));
      };
    });
    const groups = [1];
    const nobody = { users: [], groups: [] };
    const share = (users: number[]) =>
      change(request, id, { set_permissions: { view: { users, groups }, change: nobody } });
    await share([]);
    await open(page, id);
    await part(page, 'see').getByRole('combobox', { name: 'Users' }).fill('bert');
    await page.keyboard.press('Enter');
    await expect(chosen(page, 'see', 'Users')).toHaveText(['bert']);
    await share([1]);
    await save(page).click();
    await isSaved(page);
    await expect(dialog(page)).toHaveCount(0);
    const { permissions } = await stored(request, id);
    expect(permissions.view.users.sort()).toEqual([1, 2]);
  });

  test('begin again when somebody else saves in the middle of it', async ({ page, request }) => {
    const id = ownDocument(254);
    await change(request, id, { owner: 1 });
    const changes = await open(page, id);
    let isFirst = true;
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() === 'PATCH' && isFirst) {
        isFirst = false;
        // Between the question of the dialog for the newest state and its change.
        await change(request, id, { owner: 2 });
      }
      await route.fallback();
    });
    await owner(page).fill('');
    await part(page, 'see').getByRole('combobox', { name: 'Users' }).fill('bert');
    await page.keyboard.press('Enter');
    await save(page).click();
    await expect(
      dialog(page)
        .getByRole('alert')
        .filter({ hasText: /set another owner: \W*bert/ }),
    ).toBeVisible();
    // The server has refused the first request, so the other owner is still there.
    expect(changes).toHaveLength(1);
    expect((await stored(request, id)).owner).toBe(2);
  });

  test('stay in the dialog when the server fails, and the buttons wait for its answer', async ({ page }) => {
    const id = ownDocument(230);
    await open(page, id);
    await owner(page).fill('bert');
    await page.keyboard.press('Enter');
    let release = () => {};
    const waiting = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(requestsOf(id), async (route) => {
      if (route.request().method() !== 'PATCH') return route.fallback();
      await waiting;
      await route.fulfill({ status: 500, contentType: 'text/plain', body: 'Something went wrong.' });
    });
    await save(page).click();
    const saving = dialog(page).getByRole('button', { name: 'Saving' });
    await expect(saving).toBeDisabled();
    await expect(dialog(page).getByRole('button', { name: 'Cancel' })).toBeDisabled();
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toBeVisible();
    release();
    await expect(dialog(page).getByRole('alert')).toBeVisible();
    await expect(owner(page)).toHaveValue('bert');
    await expect(save(page)).toBeEnabled();
  });

  test.describe('without an answer of the server', () => {
    test.use({
      expectedMessages: [/Failed to load|Failed to fetch|Load failed|NetworkError|access control/],
    });

    test('are saved if the server has them, and stay in the dialog if not', async ({ page, request }) => {
      const id = ownDocument(255);
      await open(page, id);
      let reaches = false;
      await page.route(requestsOf(id), async (route) => {
        if (route.request().method() !== 'PATCH') return route.fallback();
        if (reaches) await route.fetch();
        await route.abort();
      });
      await part(page, 'see').getByRole('combobox', { name: 'Users' }).fill('bert');
      await page.keyboard.press('Enter');
      await save(page).click();
      await expect(dialog(page).getByRole('alert')).toContainText('nobody knows yet');
      await expect(chosen(page, 'see', 'Users')).toHaveText(['bert']);
      reaches = true;
      await save(page).click();
      await isSaved(page);
      await expect(dialog(page)).toHaveCount(0);
      expect((await stored(request, id)).permissions.view.users).toEqual([2]);
    });
  });

  test('cannot be saved with a name that nobody has', async ({ page }) => {
    const changes = await open(page, ownDocument(231));
    await owner(page).fill('Nobody');
    // The open list closes with Tab, and the dialog waits behind it.
    await page.keyboard.press('Tab');
    await expect(owner(page)).toHaveAttribute('aria-expanded', 'false');
    await save(page).click();
    await expect(dialog(page).getByRole('alert').filter({ hasText: 'Nothing was saved' })).toBeVisible();
    expect(changes).toEqual([]);
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    // The next one begins with the present state.
    await button(page).click();
    await expect(owner(page)).toHaveValue('');
    await expect(dialog(page).getByRole('alert')).toHaveCount(0);
  });

  test('the owner list can open again after leaving an unknown name', async ({ page }) => {
    await open(page, 12);
    await owner(page).fill('Nobody');
    await page.keyboard.press('Tab');
    await expect(owner(page)).not.toBeFocused();
    await expect(owner(page)).toHaveAttribute('aria-invalid', 'true');
    await expect(owner(page)).toHaveAttribute('aria-expanded', 'false');
    await dialog(page).getByRole('button', { name: 'Show choices Owner' }).click();
    await expect(page.getByRole('option', { name: 'bert', exact: true })).toBeVisible();
  });

  test('warn a user who gives the own document away, before anything is saved', async ({ page, request }) => {
    const id = ownDocument(232);
    await change(request, id, { owner: 1 });
    await asUser(page, { is_superuser: false });
    const changes = await open(page, id);
    const warning = dialog(page).getByRole('status').filter({ hasText: 'you may lose your own access' });
    await expect(warning).toHaveCount(0);
    await owner(page).fill('bert');
    await page.keyboard.press('Enter');
    await expect(warning).toBeVisible();
    // Without an owner, everybody has access.
    await dialog(page)
      .getByRole('button', { name: /^Empty the field: \W*Owner/ })
      .click();
    await expect(warning).toHaveCount(0);
    await expect(dialog(page)).toContainText('Without an owner, everybody');
    await owner(page).fill('bert');
    await page.keyboard.press('Enter');
    await expect(warning).toBeVisible();
    await owner(page).fill('Anna');
    await page.keyboard.press('Enter');
    await expect(warning).toHaveCount(0);
    expect(changes).toEqual([]);

    // An object without an owner belongs to everybody, and then only to the new owner.
    await page.keyboard.press('Escape');
    await change(request, id, { owner: null });
    await button(page).click();
    await expect(owner(page)).toHaveValue('');
    await expect(warning).toHaveCount(0);
    await owner(page).fill('bert');
    await page.keyboard.press('Enter');
    await expect(warning).toBeVisible();
  });

  test('leave the entries of the page alone', async ({ page, request }) => {
    const id = ownDocument(233);
    await page.goto(`documents/${id}/details`);
    await title(page).fill('Not saved yet');
    await button(page).click();
    await owner(page).fill('Anna');
    await page.keyboard.press('Enter');
    await owner(page).press('Enter');
    await isSaved(page);
    await expect(title(page)).toHaveValue('Not saved yet');
    const { owner: now, title: old } = await stored(request, id);
    expect(now).toBe(1);
    expect(old).toMatch(/^Delivery note/);
    // The dialog has a button with this name too, until it has faded out.
    await expect(dialog(page)).toHaveCount(0);
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  });
});

test.describe('entries of the page', () => {
  const question = (page: Page) =>
    dialog(page).getByRole('alert').filter({ hasText: 'other entries that are not saved' });
  const answer = (page: Page, name: string) => question(page).getByRole('button', { name });
  const isGone = (page: Page) => page.getByText('Saved. You cannot see this document anymore.');
  test.use({ expectedMessages: [/404/] });
  const choose = async (page: Page, name: string) => {
    await owner(page).fill(name);
    await page.keyboard.press('Enter');
  };
  /** An own document with a new title that is not saved, and the dialog over it. */
  const begin = async (page: Page, request: APIRequestContext, id: number, sharing = {}) => {
    await change(request, id, { owner: 1, ...sharing });
    await asUser(page, { permissions: [...lists, ...everything] });
    const changes = sentChanges(page);
    await page.goto(`documents/${id}/details`);
    await title(page).fill('Typed before');
    await button(page).click();
    await choose(page, 'bert');
    return changes;
  };

  test('a change of owner refreshes permissions while an earlier file is open', async ({ page }) => {
    await ownArchive(page);
    const view = { users: [1], groups: [] };
    await change(page.request, 101, { owner: 1, set_permissions: { view } });
    const document = { name: 'signed.pdf', mimeType: 'application/pdf', buffer: Buffer.from('new') };
    await page.request.post('api/documents/101/update_version/', { multipart: { document } });
    await asUser(page, { permissions: [...lists, ...everything] });
    await page.goto('documents/101/details');
    await page.getByRole('button', { name: /File versions/ }).click();
    await page.getByRole('menuitemradio', { name: /Original/ }).click();
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
    await button(page).click();
    await choose(page, 'bert');
    await save(page).click();
    await isSaved(page);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible({
      timeout: 3000,
    });
    await expect(page.getByText(/You are viewing an earlier file/)).toBeVisible();
  });

  test('are saved first when the document goes to somebody else', async ({ page, request }) => {
    const id = ownDocument(259);
    const changes = await begin(page, request, id);
    await expect(question(page)).toHaveCount(0);
    await save(page).click();
    await expect(question(page)).toBeVisible();
    // The access stays with this owner, so there is nothing to ask.
    await choose(page, 'Anna');
    await expect(question(page)).toHaveCount(0);
    await choose(page, 'bert');
    await save(page).click();
    expect(changes).toEqual([]);
    await answer(page, 'Save the entries first').click();
    await expect(isGone(page)).toBeVisible();
    await expect(page).toHaveURL(/\/documents$/);
    expect(changes).toEqual([{ title: 'Typed before' }, { owner: 2 }]);
    expect(await stored(request, id)).toMatchObject({ title: 'Typed before', owner: 2 });
  });

  test('go away only when the user says so', async ({ page, request }) => {
    const id = ownDocument(260);
    const changes = await begin(page, request, id);
    // The field is at the top of the dialog, and the question at the end.
    await page.setViewportSize({ width: 390, height: 600 });
    await owner(page).press('Enter');
    await expect(answer(page, 'Go on and lose the entries')).toBeInViewport({ ratio: 1 });
    await answer(page, 'Go on and lose the entries').click();
    await expect(isGone(page)).toBeVisible();
    await expect(page).toHaveURL(/\/documents$/);
    expect(changes).toEqual([{ owner: 2 }]);
  });

  test.describe('without an answer of the server', () => {
    test.use({
      expectedMessages: [/404|Failed to load|Failed to fetch|Load failed|NetworkError|access control/],
    });

    test('are asked about once for each owner', async ({ page, request }) => {
      const id = ownDocument(271);
      const changes = await begin(page, request, id);
      await page.route(requestsOf(id), async (route) => {
        if (route.request().method() === 'PATCH') await route.abort();
        else await route.fallback();
      });
      await save(page).click();
      await answer(page, 'Go on and lose the entries').click();
      const unknown = dialog(page).getByRole('alert').filter({ hasText: 'nobody knows yet' });
      await expect(unknown).toBeVisible();
      await expect(question(page)).toHaveCount(0);
      await expect(dialog(page)).not.toContainText('Nothing was saved');
      // The yes was for another owner.
      await choose(page, 'Clara');
      await save(page).click();
      await expect(question(page)).toBeVisible();
      await expect(dialog(page)).not.toContainText('Nothing was saved');
      await choose(page, 'bert');
      await page.unroute(requestsOf(id));
      await save(page).click();
      await expect(isGone(page)).toBeVisible();
      await expect(page).toHaveURL(/\/documents$/);
      expect(changes).toEqual([{ owner: 2 }, { owner: 2 }]);
    });
  });

  test('go away too when the user can only read the document after that', async ({ page, request }) => {
    const id = ownDocument(261);
    const view = { users: [1], groups: [] };
    await begin(page, request, id, { title: 'Stored', set_permissions: { view } });
    await save(page).click();
    await answer(page, 'Go on and lose the entries').click();
    await isSaved(page);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible();
    await expect(title(page)).toHaveValue('Stored');
    // Nothing is left to ask about.
    await page.getByRole('button', { name: 'Back to the list' }).click();
    await expect(page).toHaveURL(/\/documents$/);
  });

  test('that cannot be saved hold the document back', async ({ page, request }) => {
    const id = ownDocument(262);
    const changes = await begin(page, request, id);
    await save(page).click();
    await change(request, id, { title: 'Of somebody else' });
    await answer(page, 'Save the entries first').press('Enter');
    await expect(question(page)).toContainText('The page cannot save all of them at the moment.');
    await expect(answer(page, 'Go on and lose the entries')).toBeInViewport({ ratio: 1 });
    expect(changes).toEqual([]);
    expect((await stored(request, id)).owner).toBe(1);
    // The keyboard is still in the dialog.
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await expect(
      page.getByRole('alert').filter({ hasText: /Decide first what to keep: \W*Title/ }),
    ).toBeVisible();
    await expect(title(page)).toHaveValue('Typed before');
  });

  test('stay when somebody else takes the access away', async ({ page, request }) => {
    const id = ownDocument(263);
    await change(request, id, { owner: 1 });
    await asUser(page, { permissions: [...lists, ...everything] });
    await page.goto(`documents/${id}/details`);
    await title(page).fill('Typed before');
    await change(request, id, { owner: 2 });
    await comeBack(page);
    await expect(page.getByText(/Your entries are still on this page/)).toBeVisible();
    await expect(title(page)).toHaveValue('Typed before');
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await page.getByRole('link', { name: 'Details', exact: true }).click();
    await expect(title(page)).toHaveValue('Typed before');
    await page.getByRole('button', { name: 'Back to the list' }).click();
    await expect(page.getByRole('alertdialog', { name: /^Close/ })).toBeVisible();
  });

  test('are named in the question before the document goes to the trash', async ({ page, request }) => {
    const id = ownDocument(264);
    await change(request, id, { title: 'Stored' });
    await page.goto(`documents/${id}/details`);
    const trash = page.getByRole('button', { name: 'Delete this document' });
    const asked = page.getByRole('alertdialog', { name: 'Delete this document?' });
    const words = asked.getByText('The entries on this page that are not saved get lost.');
    await trash.click();
    await expect(asked).toBeVisible();
    await expect(words).toHaveCount(0);
    await asked.getByRole('button', { name: 'Cancel' }).click();
    await title(page).fill('Typed before');
    await trash.click();
    await expect(words).toBeVisible();
    await asked.getByRole('button', { name: 'Cancel' }).click();
    await expect(title(page)).toHaveValue('Typed before');
    await trash.click();
    await asked.getByRole('button', { name: 'Move to the trash' }).click();
    await expect(page.getByText(/^In the trash: \W*Stored/)).toBeVisible();
    await expect(page).toHaveURL(/\/documents$/);
  });
});

test.describe('the rights for one document', () => {
  test('that belongs to somebody else: it can be changed, but not shared or deleted', async ({
    page,
    request,
  }) => {
    const id = ownDocument(234);
    await change(request, id, {
      owner: 2,
      set_permissions: { view: { users: [], groups: [] }, change: { users: [1], groups: [] } },
    });
    await asUser(page, { permissions: [...lists, ...everything] });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeVisible();
    await expect(button(page)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Delete this document' })).toHaveCount(0);
  });

  test('that go away while the page is open: a message comes, and the buttons go', async ({
    page,
    request,
  }) => {
    const id = ownDocument(235);
    await change(request, id, { owner: 1 });
    await asUser(page, { permissions: [...lists, ...everything] });
    await open(page, id);
    await dialog(page)
      .getByRole('button', { name: /^Empty the field: \W*Owner/ })
      .click();
    await asUser(page, { permissions: [...lists, 'view_document'] });
    await save(page).click();
    await expect(dialog(page).getByRole('alert')).toContainText(/right/);
    await dialog(page).getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog(page)).toHaveCount(0);
    await expect(button(page)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Delete this document' })).toHaveCount(0);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible();
  });
});

test.describe('the access of many objects', () => {
  const openMany = async (page: Page) => {
    await page.goto('parts');
    await page.getByRole('button', { name: 'Share many objects' }).click();
    await expect(dialog(page)).toHaveAccessibleName(/of \W*12\W* objects$/);
  };
  const merge = (page: Page) => dialog(page).getByRole('checkbox', { name: /^Keep the present access/ });

  test('is added at first, and the dialog says what each way does', async ({ page }) => {
    await openMany(page);
    await expect(merge(page)).toBeChecked();
    await expect(dialog(page)).toContainText('nobody loses access');
    await expect(dialog(page).getByText('become visible for all users')).toHaveCount(0);
    await part(page, 'see').getByRole('combobox', { name: 'Users' }).fill('bert');
    await page.keyboard.press('Enter');
    await save(page).click();
    await expect(page.getByText('{"way":"merge","owner":null')).toBeVisible();
  });

  test('is replaced only on request, with a warning about an empty owner', async ({ page }) => {
    await openMany(page);
    await merge(page).press('Space');
    await expect(dialog(page)).toContainText('An empty field takes the present entries away.');
    await expect(dialog(page)).not.toContainText('nobody loses access');
    const warning = dialog(page).getByText('these objects become visible for all users');
    await expect(warning).toBeVisible();
    await owner(page).fill('bert');
    await page.keyboard.press('Enter');
    await expect(warning).toHaveCount(0);
    await save(page).click();
    await expect(page.getByText('{"way":"replace","owner":2')).toBeVisible();
  });
});

test.use({ expectedMessages: [/403|409|500/] });

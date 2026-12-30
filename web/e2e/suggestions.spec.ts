import type { APIRequestContext, Page, Route } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownArchive, ownDocument, test } from './test.ts';

type Suggestions = components['schemas']['Suggestions'];

const asks = /\/suggestions\/$/;
const nothing: Suggestions = {
  correspondents: [],
  document_types: [],
  storage_paths: [],
  tags: [],
  dates: [],
};

/** The invented archive has Birkenfeld Stadtwerke (2), Cobalt Telecom (3), Contract (2), House (4) and Car (5). */
const some: Suggestions = {
  correspondents: [3, 2],
  document_types: [2],
  storage_paths: [],
  tags: [5, 4],
  dates: ['2020-05-04'],
};

/** Tests only look at this one, so all of them can have the same. It is in the inbox, and has nothing else. */
async function inInbox(request: APIRequestContext, id = ownDocument(278)): Promise<number> {
  const data = { tags: [1], correspondent: null, document_type: null, storage_path: null };
  await request.patch(`api/documents/${id}/`, { data });
  return id;
}

const answers = (page: Page, answer: Suggestions) =>
  page.route(asks, (route) => route.fulfill({ json: answer }));

const state = (page: Page) => page.getByRole('status').filter({ hasText: /suggestion/i });
/** Fluent puts invisible marks around the name of the field. */
const offers = (page: Page, field: string) =>
  page.getByRole('toolbar', { name: new RegExp(`^Suggestions for \\W?${field}\\W?$`) });
const field = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });

/** Where each field is on the page. */
const places = (page: Page) =>
  page
    .locator('[data-field]')
    .evaluateAll((lines) => lines.map((line) => JSON.stringify(line.getBoundingClientRect())));

const model = /\/ai_suggestions\/$/;
const proposed: components['schemas']['AISuggestions'] = {
  ...nothing,
  title: 'Power statement',
  tags: [5],
  suggested_tags: ['Energy costs'],
  suggested_correspondents: ['Energy supplier'],
  suggested_document_types: ['Annual statement'],
  suggested_storage_paths: ['Needs a template'],
};

test.describe('language model suggestions', () => {
  // Creating a label in one browser must not hide that suggestion in the next.
  test.beforeEach(({ page }) => ownArchive(page));

  test('need a new click after an editor changes the text outside the inbox', async ({ page }) => {
    const id = 12;
    await page.request.patch(`api/documents/${id}/`, { data: { tags: [], content: 'First reading' } });
    await asUser(page, { ofServer: { ai_enabled: true } });
    let sent = 0;
    await page.route(model, (route) => {
      sent++;
      return route.fulfill({ json: proposed });
    });
    await page.setViewportSize({ width: 320, height: 730 });
    await page.goto(`documents/${id}/details`);
    const ask = page.getByRole('button', { name: 'Look for suggestions' });
    await ask.click();
    await expect(offers(page, 'Title')).toBeVisible();
    const source = page.getByRole('button', { name: /Source of the suggestions/ });
    await expect(source).toBeVisible();
    const cut = await source
      .locator('span')
      .evaluateAll((spans) => spans.some((span) => span.scrollWidth > span.clientWidth));
    expect(cut).toBe(false);
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await page.getByRole('textbox', { name: 'Content' }).fill('Another reading');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    await page.getByRole('link', { name: 'Details', exact: true }).click();
    await expect(ask).toBeVisible();
    expect(sent).toBe(1);
    await ask.click();
    await expect(offers(page, 'Title')).toBeVisible();
    expect(sent).toBe(2);
  });

  test('keep a local request local after a change of preference in another tab', async ({ page }) => {
    const id = 12;
    await page.request.patch(`api/documents/${id}/`, { data: { tags: [] } });
    const stored = await asUser(page, {
      ofServer: { ai_enabled: true },
      settings: { document_editing: { suggestion_source: 'ml' } },
    });
    await answers(page, some);
    let sent = 0;
    await page.route(model, (route) => {
      sent++;
      return route.fulfill({ json: proposed });
    });
    await page.goto(`documents/${id}/details`);
    await page.getByRole('button', { name: 'Look for suggestions' }).click();
    await expect(offers(page, 'Tags')).toBeVisible();
    stored.settings.document_editing = { suggestion_source: 'ai' };
    await page.evaluate(() => {
      const { pathname } = new URL(document.baseURI);
      new BroadcastChannel(`depaper ${pathname}`).postMessage('preferences-changed');
    });
    await expect(
      page.getByRole('button', { name: /Source of the suggestions.*Language model/ }),
    ).toBeVisible();
    await expect(page.getByRole('button', { name: 'Look for suggestions' })).toBeVisible();
    expect(sent).toBe(0);
  });

  test.describe('when the model fails', () => {
    test.use({ expectedMessages: [/status of 502/] });
    test('keep local suggestions and wait for an explicit retry', async ({ page }) => {
      const id = await inInbox(page.request, 12);
      await asUser(page, {
        ofServer: { ai_enabled: true },
        settings: { document_editing: { suggestion_source: 'both' } },
      });
      await answers(page, some);
      let sent = 0;
      await page.route(model, (route) => {
        sent++;
        return route.fulfill(
          sent === 1 ? { status: 502, json: { detail: 'Unavailable' } } : { json: proposed },
        );
      });
      await page.clock.install();
      await page.goto(`documents/${id}/details`);
      await expect(page.getByText('The suggestions did not load.')).toBeVisible();
      // The page tries other failed requests again after one second.
      await page.clock.runFor(4500);
      await expect(page.getByText('The suggestions did not load.')).toBeVisible();
      await expect(offers(page, 'Tags')).toBeVisible();
      expect(sent).toBe(1);
      await page.getByRole('button', { name: 'Try again' }).click();
      await expect(offers(page, 'Title')).toBeVisible();
      expect(sent).toBe(2);
    });
  });

  test('let an editor combine sources, undo a title and review a new tag', async ({ page }) => {
    const id = await inInbox(page.request, 12);
    await asUser(page, {
      ofServer: { ai_enabled: true },
      settings: { document_editing: { auto_suggest: false, suggestion_source: 'ml' } },
    });
    let sent = 0;
    await page.route(model, (route) => {
      sent++;
      return route.fulfill({ json: proposed });
    });
    await answers(page, some);
    await page.goto(`documents/${id}/details`);
    const title = page.getByRole('textbox', { name: 'Title' });
    await expect(title).toBeVisible();
    const before = await title.inputValue();
    expect(sent).toBe(0);
    await page.getByRole('button', { name: /Source of the suggestions/ }).click();
    await page.getByRole('menuitemradio', { name: 'Both' }).click();
    await page.getByRole('button', { name: 'Look for suggestions' }).click();
    const offer = offers(page, 'Title').getByRole('button', { name: proposed.title });
    await expect(offer).toBeVisible();
    expect(sent).toBe(1);
    await expect(offers(page, 'Tags').getByRole('button', { name: 'Car', exact: true })).toHaveCount(1);
    await expect(offers(page, 'Correspondent')).toBeVisible();
    await offer.click();
    await expect(title).toHaveValue(proposed.title);
    await offers(page, 'Title')
      .getByRole('button', { name: /Back to/ })
      .press('Enter');
    await expect(title).toHaveValue(before);
    await page.getByRole('button', { name: 'New names' }).click();
    await expect(page.getByRole('menuitem', { name: 'Needs a template' })).toHaveCount(0);
    await page.getByRole('menuitem', { name: 'Energy costs' }).click();
    const dialog = page.getByRole('dialog', { name: 'New tag' });
    await expect(dialog.getByRole('textbox', { name: 'Name', exact: true })).toHaveValue('Energy costs');
    await dialog.getByRole('button', { name: 'Create', exact: true }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText('Energy costs', { exact: true })).toBeVisible();
    const stored = await (await page.request.get(`api/documents/${id}/`)).json();
    expect(stored.tags).toEqual([1]);
    expect(stored.title).toBe(before);
  });

  test('restore the old correspondent after creating a suggested one', async ({ page }) => {
    const id = await inInbox(page.request, 12);
    await page.request.patch(`api/documents/${id}/`, { data: { correspondent: 3 } });
    await asUser(page, { ofServer: { ai_enabled: true } });
    await page.route(model, (route) => route.fulfill({ json: proposed }));
    await page.goto(`documents/${id}/details`);
    const current = field(page, 'Correspondent');
    await expect(current).toHaveValue('Cobalt Telecom');
    await page.getByRole('button', { name: 'New names' }).click();
    await page.getByRole('menuitem', { name: 'Energy supplier' }).click();
    const dialog = page.getByRole('dialog', { name: 'New correspondent' });
    await dialog.getByRole('button', { name: 'Create', exact: true }).click();
    await expect(current).toHaveValue('Energy supplier');
    await offers(page, 'Correspondent')
      .getByRole('button', { name: /Back to.*Cobalt Telecom/ })
      .press('Enter');
    await expect(current).toHaveValue('Cobalt Telecom');
  });

  test('leave new names out for an editor who cannot create them', async ({ page }) => {
    const id = await inInbox(page.request, 12);
    await asUser(page, {
      permissions: ['view_document', 'change_document', 'view_tag'],
      ofServer: { ai_enabled: true },
    });
    await page.route(model, (route) => route.fulfill({ json: proposed }));
    await page.goto(`documents/${id}/details`);
    await expect(offers(page, 'Title')).toBeVisible();
    await expect(page.getByRole('button', { name: 'New names' })).toHaveCount(0);
  });

  test('never contact the model with AI disabled', async ({ page }) => {
    const id = await inInbox(page.request, 12);
    let sent = 0;
    await page.route(model, (route) => {
      sent++;
      return route.fulfill({ json: proposed });
    });
    await answers(page, some);
    await page.goto(`documents/${id}/details`);
    await expect(offers(page, 'Tags')).toBeVisible();
    await expect(page.getByRole('button', { name: /Source of the suggestions/ })).toHaveCount(0);
    expect(sent).toBe(0);
  });
});

test.describe('suggestions', () => {
  test('come by themselves for a document from the inbox, and move nothing', async ({ page, request }) => {
    const id = await inInbox(request);
    let release = () => {};
    const waiting = new Promise<void>((done) => {
      release = done;
    });
    await page.route(asks, async (route) => {
      await waiting;
      await route.fulfill({ json: some });
    });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByRole('button', { name: 'Looking for suggestions…' })).toBeVisible();
    // The form works meanwhile. What the user types stays where it is.
    const title = page.getByRole('textbox', { name: 'Title' });
    await title.fill('While');
    await expect(field(page, 'Tags')).toBeVisible();
    const before = await places(page);
    release();
    await expect(state(page)).toHaveText(/^\W?6\W? suggestions$/);
    expect(await places(page)).toEqual(before);
    await expect(title).toBeFocused();
    await page.keyboard.type(' typing');
    await expect(title).toHaveValue('While typing');
  });

  test('go into the form with one click, and nothing is saved before', async ({ page, request }) => {
    const id = await inInbox(request);
    await answers(page, some);
    const changes: string[] = [];
    page.on('request', (one) => {
      if (one.method() !== 'GET') changes.push(one.url());
    });
    await page.goto(`documents/${id}/details`);
    await offers(page, 'Correspondent').getByRole('button', { name: 'Cobalt Telecom' }).click();
    await expect(field(page, 'Correspondent')).toHaveValue('Cobalt Telecom');
    await expect(offers(page, 'Correspondent').getByRole('button')).toHaveText(['Birkenfeld Stadtwerke']);
    await offers(page, 'Document type').getByRole('button', { name: 'Contract' }).click();
    await expect(field(page, 'Document type')).toHaveValue('Contract');
    await expect(offers(page, 'Document type')).toHaveCount(0);
    await offers(page, 'Tags').getByRole('button', { name: 'Car' }).click();
    await offers(page, 'Tags').getByRole('button', { name: 'House' }).click();
    const tags = page.locator('[data-field="tags"]');
    for (const name of ['Inbox', 'Car', 'House'])
      await expect(tags.getByText(name, { exact: true })).toBeVisible();
    await offers(page, 'Date').getByRole('button').click();
    await expect(page.getByRole('textbox', { name: 'Date' })).toHaveValue('05/04/2020');
    await expect(state(page)).toHaveText(/^\W?1\W? suggestion$/);
    expect(changes).toEqual([]);

    await page.getByRole('button', { name: 'Discard changes' }).click();
    await expect(field(page, 'Correspondent')).toHaveValue('');
    await expect(state(page)).toHaveText(/^\W?6\W? suggestions$/);
  });

  test('leave a way back to the value before', async ({ page, request }) => {
    const id = ownDocument(279) + 5;
    await request.patch(`api/documents/${id}/`, { data: { tags: [], correspondent: 1 } });
    await answers(page, { ...nothing, correspondents: [3, 2] });
    await page.goto(`documents/${id}/details`);
    await page.getByRole('button', { name: 'Look for suggestions' }).click();
    await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
    const cobalt = offers(page, 'Correspondent').getByRole('button', { name: 'Cobalt Telecom' });
    const back = offers(page, 'Correspondent').getByRole('button', {
      name: /^Back to \W?Alder & Finch Insurance\W?$/,
    });
    await expect(cobalt).toBeVisible();
    await expect(back).toHaveCount(0);
    await cobalt.click();
    await expect(field(page, 'Correspondent')).toHaveValue('Cobalt Telecom');
    // The old value is no suggestion, so only the other one counts.
    await expect(state(page)).toHaveText(/^\W?1\W? suggestion$/);
    await back.click();
    await expect(field(page, 'Correspondent')).toHaveValue('Alder & Finch Insurance');
    // Everything else stays, and the suggestion is there again.
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Another title');
    await expect(back).toHaveCount(0);
    await expect(cobalt).toBeVisible();
  });

  test('are saved like other entries', async ({ page, request }) => {
    const id = ownDocument(279);
    await request.patch(`api/documents/${id}/`, { data: { tags: [1], correspondent: null } });
    await answers(page, { ...nothing, correspondents: [3], tags: [5] });
    await page.goto(`documents/${id}/details`);
    // A part of a name that the user has typed does not stay beside the taken one.
    await field(page, 'Correspondent').fill('Coba');
    await expect(page.getByRole('option', { name: 'Cobalt Telecom' })).toBeVisible();
    // The open list hides the rest of the page from the roles, but not from the pointer.
    await page.locator('[data-field="correspondent"] button', { hasText: 'Cobalt Telecom' }).click();
    await expect(field(page, 'Correspondent')).toHaveValue('Cobalt Telecom');
    await offers(page, 'Tags').getByRole('button', { name: 'Car' }).click();
    await expect(state(page)).toHaveText('No more suggestions');
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
    const saved = await (await request.get(`api/documents/${id}/`)).json();
    expect(saved).toMatchObject({ correspondent: 3, tags: [1, 5] });
  });

  test('need a click for a document outside of the inbox', async ({ page, request }) => {
    const id = ownDocument(279) + 1;
    let count = 0;
    await page.route(asks, (route) => {
      count += 1;
      return route.fulfill({ json: count === 1 ? nothing : { ...nothing, correspondents: [3] } });
    });
    await page.goto(`documents/${id}/details`);
    const ask = page.getByRole('button', { name: 'Look for suggestions' });
    await expect(ask).toBeVisible();
    await expect(field(page, 'Correspondent')).toBeVisible();
    expect(count).toBe(0);
    await ask.click();
    await expect(state(page)).toHaveText('No suggestions');
    // The user can ask again, for example after a new rule.
    await page.getByRole('button', { name: 'Look again' }).click();
    await expect(state(page)).toHaveText(/^\W?1\W? suggestion$/);
    expect(count).toBe(2);
    const { correspondent } = await (await request.get(`api/documents/${id}/`)).json();
    expect(correspondent).toBeNull();
  });

  test('do not come by themselves when the user does not want it', async ({ page, request }) => {
    const id = await inInbox(request);
    await asUser(page, { settings: { document_editing: { auto_suggest: false } } });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByRole('button', { name: 'Look for suggestions' })).toBeVisible();
    await expect(field(page, 'Tags')).toBeVisible();
    await expect(page.getByRole('toolbar', { name: /^Suggestions for/ })).toHaveCount(0);
  });

  test('of one document never appear at the next one', async ({ page, request }) => {
    const id = await inInbox(request);
    const next = ownDocument(279) + 2;
    let late: Route | undefined;
    await page.route(asks, (route) => {
      late = route;
    });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByRole('button', { name: 'Looking for suggestions…' })).toBeVisible();
    await page.evaluate((path) => {
      history.pushState(null, '', path);
      dispatchEvent(new PopStateEvent('popstate'));
    }, `/paperless/documents/${next}/details`);
    await expect(page.getByRole('button', { name: 'Look for suggestions' })).toBeVisible();
    // The page does not wait for this answer any more, so the browser can refuse it.
    await late?.fulfill({ json: some }).catch(() => {});
    await expect(page.getByRole('button', { name: 'Look for suggestions' })).toBeVisible();
    await expect(page.getByRole('toolbar', { name: /^Suggestions for/ })).toHaveCount(0);
  });

  test.describe('that fail', () => {
    test.use({ expectedMessages: [/status of (403|500)/] });

    // With a 500, the page asks again by itself for some seconds.
    for (const [place, status] of [403, 500].entries()) {
      test(`with ${status} say so, and the form still saves`, async ({ page, request }) => {
        const id = ownDocument(279) + 3 + place;
        await request.patch(`api/documents/${id}/`, { data: { tags: [], correspondent: null } });
        await page.route(asks, (route) => route.fulfill({ status, json: { detail: 'No.' } }));
        await page.goto(`documents/${id}/details`);
        await page.getByRole('button', { name: 'Look for suggestions' }).click();
        await expect(page.getByText('The suggestions did not load.')).toBeVisible();
        await page.getByRole('textbox', { name: 'Title' }).fill('A title all the same');
        await page.getByRole('button', { name: 'Save', exact: true }).click();
        await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
        await answers(page, { ...nothing, correspondents: [3] });
        // After a 500, the page can be faster than this click.
        const again = page.getByRole('button', { name: 'Try again' });
        if (status === 403) await again.click();
        await expect(state(page)).toHaveText(/^\W?1\W? suggestion$/, { timeout: 40_000 });
      });
    }
  });

  test('work with the keyboard, and a typed name takes none', async ({ page, request, browserName }) => {
    const id = await inInbox(request);
    await answers(page, some);
    // Safari goes with Tab only to the fields, until the user changes this.
    const tab = browserName === 'webkit' ? 'Alt+Tab' : 'Tab';
    await page.goto(`documents/${id}/details`);
    const [cobalt, other] = ['Cobalt Telecom', 'Birkenfeld Stadtwerke'].map((name) =>
      offers(page, 'Correspondent').getByRole('button', { name }),
    );
    await expect(state(page)).toHaveText(/6/);
    await field(page, 'Correspondent').focus();
    await page.keyboard.press(tab);
    await expect(cobalt as NonNullable<typeof cobalt>).toBeFocused();
    // The offers came while the user went through the fields.
    await page.keyboard.type('Power and light');
    await expect(field(page, 'Correspondent')).toHaveValue('');
    await page.keyboard.press('Enter');
    await expect(field(page, 'Correspondent')).toHaveValue('Cobalt Telecom');
    await expect(other as NonNullable<typeof other>).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(field(page, 'Correspondent')).toHaveValue('Birkenfeld Stadtwerke');
    // The first one is a suggestion again.
    await expect(cobalt as NonNullable<typeof cobalt>).toBeFocused();

    const type = offers(page, 'Document type').getByRole('button', { name: 'Contract' });
    await type.focus();
    await page.keyboard.press('Space');
    await expect(field(page, 'Document type')).toHaveValue('Contract');
    await expect(field(page, 'Document type')).toBeFocused();
  });

  test('that do not fit are in a menu', async ({ page, request }) => {
    const id = await inInbox(request);
    await answers(page, { ...nothing, tags: [2, 3, 4, 5, 6, 7, 8, 9] });
    await page.setViewportSize({ width: 320, height: 800 });
    await page.goto(`documents/${id}/details`);
    const more = offers(page, 'Tags').getByRole('button', { name: /^\W?\d\W? more$/ });
    await expect(more).toBeVisible();
    // Each visible one shows its whole name.
    const isCut = (button: Element) => {
      const name = button.querySelector('span');
      return !!name && name.scrollWidth > name.clientWidth;
    };
    const visible = await offers(page, 'Tags').getByRole('button').all();
    expect(visible.length).toBeGreaterThan(1);
    for (const button of visible) expect(await button.evaluate(isCut)).toBe(false);
    await more.click();
    await expect(page.getByRole('menuitem')).toHaveCount(8);
    await page.getByRole('menuitem').last().click();
    await expect(page.getByRole('menu')).toHaveCount(0);
    await expect(state(page)).toHaveText(/7/);
  });

  test.describe('with a long name', () => {
    const long = 'Association of the owners of the houses at the northern shore of the lake';

    /** The IDs of new correspondents with these names, and a document without one, in an archive of this test. */
    async function withNames(page: Page, names: string[]): Promise<number> {
      await ownArchive(page);
      const correspondents: number[] = [];
      for (const name of names) {
        const answer = await page.request.post('api/correspondents/', { data: { name } });
        correspondents.push((await answer.json()).id);
      }
      await answers(page, { ...nothing, correspondents, tags: [2, 3, 4, 5, 6] });
      return inInbox(page.request, 12);
    }
    const widthOf = (name: Element) => ({ whole: name.scrollWidth, visible: name.clientWidth });

    test('show the beginning of the first one, and the others in the menu', async ({ page }) => {
      const id = await withNames(page, [long, 'Short']);
      await page.goto(`documents/${id}/details`);
      const first = offers(page, 'Correspondent').getByRole('button', { name: long, exact: true });
      await expect(first).toBeVisible();
      const { whole, visible } = await first.locator('span').evaluate(widthOf);
      expect(visible).toBeLessThan(whole);
      expect(visible).toBeGreaterThan(60);
      // A real pointer comes from somewhere.
      await page.mouse.move(600, 100);
      await first.hover();
      await expect(page.getByRole('tooltip')).toHaveText(long);
      await page.mouse.move(600, 100);
      await expect(page.getByRole('tooltip')).toHaveCount(0);
      await offers(page, 'Correspondent')
        .getByRole('button', { name: /^\W?1\W? more$/ })
        .click();
      await expect(page.getByRole('menuitem')).toHaveText([long, 'Short']);
      await page.keyboard.press('Escape');
      await first.click();
      await expect(field(page, 'Correspondent')).toHaveValue(long);
    });

    test('keep the focus after a choice from the menu that was the last one', async ({ page }) => {
      const id = await withNames(page, [long, 'Short']);
      await page.setViewportSize({ width: 390, height: 800 });
      await page.goto(`documents/${id}/details`);
      const area = offers(page, 'Tags');
      const more = area.getByRole('button', { name: /^\W?\d\W? more$/ });
      // After some choices, the rest fits into the line, and the button of the menu goes away.
      await expect(more).toBeVisible();
      for (let left = 5; await more.isVisible(); left -= 1) {
        expect(left).toBeGreaterThan(0);
        await more.focus();
        await page.keyboard.press('Enter');
        await expect(page.getByRole('menuitem')).toHaveCount(left);
        await page.keyboard.press('Enter');
        await expect(page.getByRole('menu')).toHaveCount(0);
        await expect(page.locator('[data-field="tags"] :focus')).toHaveCount(1);
      }
      await expect(area.locator('button:focus')).toHaveCount(1);
    });
  });

  test('leave the rest of their line to the field', async ({ page, request }) => {
    const id = await inInbox(request);
    await answers(page, { ...nothing, correspondents: [3] });
    await page.goto(`documents/${id}/details`);
    const offer = offers(page, 'Correspondent').getByRole('button');
    await expect(offer).toBeVisible();
    const box = await offer.boundingBox();
    if (!box) throw new Error('the offer has no place');
    await page.mouse.click(box.x - 20, box.y + box.height / 2);
    await expect(field(page, 'Correspondent')).toBeFocused();
  });

  test('are not there for somebody who may only read', async ({ page, request }) => {
    const id = await inInbox(request);
    const permissions = ['view_uisettings', 'view_document', 'view_correspondent', 'view_tag'];
    await asUser(page, { permissions });
    let count = 0;
    page.on('request', (one) => {
      if (asks.test(one.url())) count += 1;
    });
    await page.goto(`documents/${id}/details`);
    await expect(page.getByText('You can read this document, but not change it.')).toBeVisible();
    await expect(page.getByRole('button', { name: /suggestions/ })).toHaveCount(0);
    expect(count).toBe(0);
  });
});

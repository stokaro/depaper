import type { APIRequestContext, Page } from '@playwright/test';
import type { components } from '../src/api/schema.ts';
import { asUser, expect, ownDocument, ownStack, ownTag, sentChanges, shownDocuments, test } from './test.ts';
import { violations } from './violations.ts';

type Document = components['schemas']['Document'];

const save = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });
const saved = (page: Page) => page.getByText('Saved.', { exact: true });
const title = (page: Page) => page.getByRole('textbox', { name: 'Title' });
const field = (page: Page, name: string) => page.getByRole('combobox', { name });
const date = (page: Page) => page.getByRole('textbox', { name: 'Date' });
const incomplete = 'This is no complete date. Type it as';
const refusal = (page: Page, name: string) =>
  page.getByRole('alert').filter({ hasText: new RegExp(`Nothing was saved.*${name}`) });

const change = (request: APIRequestContext, id: number, data: Partial<Document>) =>
  request.patch(`api/documents/${id}/`, { data });

async function open(page: Page, id: number): Promise<unknown[]> {
  const changes = sentChanges(page);
  await page.goto(`documents/${id}/details`);
  await expect(title(page)).toBeVisible();
  return changes;
}

test.describe('a date', () => {
  test('is typed in many ways, and the field shows what it means', async ({ page, request }) => {
    const id = ownDocument(80);
    await change(request, id, { created: '2020-05-06' });
    const changes = await open(page, id);
    await expect(date(page)).toHaveValue('05/06/2020');
    // The browser is in Auckland, so its new year begins before the one of this program.
    const thisYear = await page.evaluate(() => new Date().getFullYear());
    for (const [typed, shown, stored] of [
      ['03/09/2024', '03/09/2024', '2024-03-09'],
      ['3.4.24', '03/04/2024', '2024-03-04'],
      ['030487', '03/04/1987', '1987-03-04'],
      ['12311999', '12/31/1999', '1999-12-31'],
      ['0309', `03/09/${thisYear}`, `${thisYear}-03-09`],
      ['2004-03-04', '03/04/2004', '2004-03-04'],
    ] as const) {
      await date(page).fill(typed);
      await title(page).click();
      await expect(date(page)).toHaveValue(shown);
      await save(page).click();
      await expect(saved(page)).toBeVisible();
      expect(changes.at(-1)).toEqual({ created: stored });
    }
    // The user can also press Enter right after the last digit.
    await date(page).fill('070825');
    await date(page).press('Enter');
    await expect(saved(page)).toBeVisible();
    await expect(date(page)).toHaveValue('07/08/2025');
    expect(changes.at(-1)).toEqual({ created: '2025-07-08' });
  });

  test('that is not complete stays, stops the save, and says so at the field', async ({ page, request }) => {
    const id = ownDocument(81);
    await change(request, id, { created: '2020-01-06' });
    const changes = await open(page, id);
    await title(page).fill('Changed together with the date');
    for (const typed of ['1/6', '1/6/2', '010', '01/06/202', 'January 6', '']) {
      await date(page).fill(typed);
      await expect(page.getByText(incomplete)).toHaveCount(0);
      await title(page).click();
      await expect(page.getByText(incomplete)).toContainText('MM/DD/YYYY');
      await expect(date(page)).toHaveValue(typed);
      await save(page).click();
      await expect(refusal(page, 'Date')).toBeVisible();
      // The keyboard is where the user has to go on.
      await expect(date(page)).toBeFocused();
    }
    expect(changes).toEqual([]);
    await expect(date(page)).toHaveAttribute('placeholder', 'MM/DD/YYYY');
    await date(page).fill('02032021');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(changes).toEqual([{ title: 'Changed together with the date', created: '2021-02-03' }]);
  });

  test('comes back with "Discard"', async ({ page, request }) => {
    const id = ownDocument(82);
    await change(request, id, { created: '2020-01-06' });
    const changes = await open(page, id);
    await date(page).fill('1/6');
    await title(page).click();
    await expect(page.getByText(incomplete)).toBeVisible();
    await page.getByRole('button', { name: 'Discard changes' }).click();
    await expect(date(page)).toHaveValue('01/06/2020');
    await expect(page.getByText(incomplete)).toHaveCount(0);
    expect(changes).toEqual([]);
  });

  test('that does not exist is marked and not sent', async ({ page, request }) => {
    const id = ownDocument(83);
    await change(request, id, { created: '2020-01-06' });
    const changes = await open(page, id);
    await date(page).fill('04312025');
    // The user does not have to leave the field for it.
    await expect(page.getByText(/This month has no day \W*31\W*\./)).toBeVisible();
    await expect(date(page)).toHaveAttribute('aria-invalid', 'true');
    await save(page).click();
    await expect(refusal(page, 'Date')).toBeVisible();
    await expect(date(page)).toHaveValue('04312025');
    await expect(date(page)).toBeFocused();
    expect(changes).toEqual([]);
    await date(page).fill('04302025');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(changes).toEqual([{ created: '2025-04-30' }]);
  });

  test('of a very old document stays', async ({ page, request }) => {
    const id = ownDocument(84);
    await change(request, id, { created: '0850-03-04' });
    const changes = await open(page, id);
    await expect(date(page)).toHaveValue('03/04/0850');
    await date(page).click();
    await title(page).fill('A copy of an old charter');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    // A typed year like this one is a mistake, or comes from another calendar.
    await date(page).fill('03/05/0962');
    await expect(page.getByText(/Type a year from \W*1500\W* to \W*2999\W*\./)).toBeVisible();
    await save(page).click();
    await expect(refusal(page, 'Date')).toBeVisible();
    await date(page).fill('03/05/1562');
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(changes).toEqual([{ title: 'A copy of an old charter' }, { created: '1562-03-05' }]);
  });

  test('of eight digits stands below the field in words, also for a save with the keyboard', async ({
    page,
    request,
  }) => {
    const id = ownDocument(100);
    await change(request, id, { created: '2020-01-06' });
    // The texts stay English, so only the dates are German.
    await asUser(page, { settings: { date_display: { date_locale: 'de-de' } } });
    const changes = await open(page, id);
    const typed = page.getByRole('textbox', { name: 'Date' });
    for (const [digits, words, stored] of [
      ['20121103', '3. November 2012', '2012-11-03'],
      ['20090315', '15. März 2009', '2009-03-15'],
      ['04032010', '4. März 2010', '2010-03-04'],
    ] as const) {
      await typed.fill(digits);
      await expect(page.getByText(words)).toBeVisible();
      await expect(typed).toHaveAccessibleDescription(new RegExp(words));
      await typed.press('Control+s');
      await expect.poll(() => changes.at(-1)).toEqual({ created: stored });
      await expect(typed).toBeEnabled();
    }
  });

  test('can come from the calendar, with the keyboard too', async ({ page, request }) => {
    const id = ownDocument(89);
    await change(request, id, { created: '2020-01-06' });
    const changes = await open(page, id);
    await date(page).fill('02/05/2021');
    await page.getByRole('button', { name: /^Show calendar: \W*Date/ }).press('Enter');
    const calendar = page.getByRole('grid', { name: 'February 2021' });
    await expect(calendar).toBeVisible();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Enter');
    await expect(calendar).toHaveCount(0);
    await expect(date(page)).toHaveValue('02/06/2021');
    await expect(page.getByRole('button', { name: /^Show calendar/ })).toBeFocused();
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    expect(changes).toEqual([{ created: '2021-02-06' }]);
  });
});

test.describe('a typed name', () => {
  test('is taken with Enter and when the user leaves the field', async ({ page, request }) => {
    const id = ownDocument(85);
    await change(request, id, { correspondent: null, document_type: null, tags: [] });
    const changes = await open(page, id);
    await field(page, 'Correspondent').click();
    await page.keyboard.type('cobalt telecom');
    await page.keyboard.press('Tab');
    await expect(field(page, 'Correspondent')).toHaveValue('Cobalt Telecom');
    // Enter also takes a part of a name when only one entry has it.
    await field(page, 'Document type').click();
    await page.keyboard.type('voic');
    await page.keyboard.press('Enter');
    await expect(field(page, 'Document type')).toHaveValue('Invoice');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await field(page, 'Tags').click();
    await page.keyboard.type('WARRANTY');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('listbox')).toHaveCount(0);
    await expect(page.getByRole('row', { name: 'Warranty' })).toBeVisible();
    await page.keyboard.type('inbox');
    // The open list hides the rest of the page from screen readers, but not from the mouse.
    await page.getByRole('textbox', { name: 'Title', includeHidden: true }).click();
    await expect(page.getByRole('row', { name: 'Inbox' })).toBeVisible();
    await expect(field(page, 'Tags')).toHaveValue('');
    // A tag that is there already stays.
    await field(page, 'Tags').click();
    await page.keyboard.type('inbox');
    await page.keyboard.press('Enter');
    await expect(field(page, 'Tags')).toHaveValue('');
    await expect(page.getByRole('row', { name: 'Inbox' })).toBeVisible();
    expect(changes).toEqual([]);
    // Nothing waits any more, so Enter saves.
    await page.keyboard.press('Enter');
    await expect(saved(page)).toBeVisible();
    expect(changes).toEqual([{ correspondent: 3, document_type: 1, tags: [8, 1] }]);
  });

  test('that is not in the list stays, stops the save and can be created', async ({ page, request }) => {
    const id = ownDocument(86);
    await change(request, id, { correspondent: 3, tags: [] });
    const changes = await open(page, id);
    const name = `Bank ${id} ${Math.random()}`;
    await title(page).fill('Changed together with a new name');
    await field(page, 'Correspondent').fill(name);
    await page.keyboard.press('Tab');
    await expect(field(page, 'Correspondent')).toHaveValue(name);
    await expect(page.getByText('This name is not in the list.')).toBeVisible();
    // It is an entry like any other.
    await page.getByRole('link', { name: 'Content', exact: true }).click();
    await page.getByRole('button', { name: 'Back to the list' }).click();
    const question = page.getByRole('alertdialog', { name: /^Close/ });
    await question.getByRole('button', { name: 'Stay here' }).click();
    await save(page).click();
    await expect(refusal(page, 'Correspondent')).toBeVisible();
    await expect(field(page, 'Correspondent')).toBeFocused();
    await expect(field(page, 'Correspondent')).toHaveValue(name);
    expect(changes).toEqual([]);
    expect(await violations(page)).toEqual([]);

    await page.getByRole('button', { name: /^Create “/ }).click();
    const dialog = page.getByRole('dialog', { name: 'New correspondent' });
    await expect(dialog.getByRole('textbox', { name: 'Name' })).toHaveValue(name);
    await dialog.getByRole('button', { name: 'Create' }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText('This name is not in the list.')).toHaveCount(0);
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    await expect(field(page, 'Correspondent')).toHaveValue(name);
    expect(changes).toHaveLength(1);
    expect((changes[0] as Document).correspondent).toBeGreaterThan(3);
  });

  test('goes away with Escape and with "Discard"', async ({ page, request }) => {
    const id = ownDocument(87);
    await change(request, id, { correspondent: 3 });
    await open(page, id);
    const correspondent = field(page, 'Correspondent');
    await correspondent.fill('Nobody has this name');
    await page.keyboard.press('Tab');
    await expect(save(page)).toBeEnabled();
    await correspondent.click();
    await page.keyboard.press('Escape');
    await expect(correspondent).toHaveValue('Cobalt Telecom');
    await expect(save(page)).toBeDisabled();
    await correspondent.fill('Nobody has this name');
    await page.keyboard.press('Tab');
    await page.getByRole('button', { name: 'Discard' }).click();
    await expect(correspondent).toHaveValue('Cobalt Telecom');
    await expect(page.getByText('This name is not in the list.')).toHaveCount(0);
  });

  test('is not guessed when two entries have it, and only some users can create one', async ({ page }) => {
    await asUser(page, {
      permissions: ['view_uisettings', 'view_document', 'change_document', 'view_correspondent', 'view_tag'],
    });
    await page.route('**/api/correspondents/*', (route) =>
      route.fulfill({
        json: {
          count: 3,
          next: null,
          previous: null,
          results: ['Bank', 'Bank', 'bank'].map((name, index) => ({ id: index + 1, name })),
        },
      }),
    );
    const changes = await open(page, ownDocument(88));
    const correspondent = field(page, 'Correspondent');
    await correspondent.fill('BANK');
    await page.keyboard.press('Tab');
    await expect(page.getByText('More than one entry has this name.')).toBeVisible();
    // One entry is written in exactly this way.
    await correspondent.fill('bank');
    await page.keyboard.press('Tab');
    await expect(page.getByText('More than one entry has this name.')).toHaveCount(0);
    await correspondent.fill('Nobody has this name');
    await page.keyboard.press('Tab');
    await expect(page.getByText('This name is not in the list.')).toBeVisible();
    await expect(page.getByRole('button', { name: /^Create/ })).toHaveCount(0);
    expect(changes).toEqual([]);
  });
});

test.describe('a stack of thirty documents on pages of ten', () => {
  // Sixty requests, and thirty previews.
  test.slow();

  /** The list of these documents in pages of ten, with one of them open. Gives all in their order. */
  async function openAt(page: Page, request: APIRequestContext, tag: number, place: number) {
    await asUser(page, { settings: { documentListSize: 10 } });
    const answer = await request.get(`api/documents/?tags__id__all=${tag}&page_size=100`);
    const ids: number[] = (await answer.json()).results.map((document: Document) => document.id);
    expect(ids).toHaveLength(30);
    const number = Math.ceil(place / 10);
    await page.goto(`documents?tags__id__all=${tag}${number > 1 ? `&page=${number}` : ''}`);
    await expect.poll(() => shownDocuments(page)).toEqual(ids.slice((number - 1) * 10, number * 10));
    await page
      .locator(`[data-document="${ids[place - 1]}"]`)
      .getByRole('link')
      .first()
      .click();
    return ids;
  }

  const opened = (page: Page, id: number | undefined) =>
    expect(page).toHaveURL(new RegExp(`/documents/${id}/details$`));

  /** Goes on to the end, and takes these documents out of the list. Gives what was opened. */
  async function fileAll(page: Page, count: number, leaves: (index: number) => boolean) {
    const seen: number[] = [];
    for (let index = 0; index < count; index += 1) {
      await expect(title(page)).toBeVisible();
      const id = Number(/documents\/(\d+)\//.exec(page.url())?.[1]);
      seen.push(id);
      if (leaves(index)) await page.getByRole('button', { name: /^Remove Zz/ }).click();
      else await title(page).fill(`Filed ${index}`);
      await page
        .getByRole('button', { name: index < count - 1 ? 'Save and open next' : 'Save and go to list' })
        .click();
      await expect(page).not.toHaveURL(new RegExp(`/documents/${id}/`));
      // The new page is there when its fields are.
      await expect(page.getByRole('button', { name: new RegExp(`^Copy the ID \\W*${id}`) })).toHaveCount(0);
    }
    await expect(page).toHaveURL(/\/documents\?/);
    return seen;
  }

  test('is filed to the end when each save takes a document out', async ({ page, request }) => {
    const tag = await ownTag(request, ownStack(0));
    const ids = await openAt(page, request, tag, 1);
    expect(await fileAll(page, 30, () => true)).toEqual(ids);
    await expect(page.getByText('No document matches these filters.')).toBeVisible();
  });

  test('is filed to the end when some of them stay', async ({ page, request }) => {
    const tag = await ownTag(request, ownStack(1));
    const ids = await openAt(page, request, tag, 1);
    // The tenth one leaves at the border of the first page.
    expect(await fileAll(page, 30, (index) => index % 10 === 9 || index % 7 === 3)).toEqual(ids);
  });

  test('goes on at the right place when others arrive before it', async ({ page, request }) => {
    const tag = await ownTag(request, ownStack(2));
    const ids = await openAt(page, request, tag, 10);
    await opened(page, ids[9]);
    await expect(page.getByText(/^\W*10\W* of \W*30\W*$/)).toBeVisible();
    for (const id of ownStack(4).slice(0, 3)) {
      await change(request, id, { created: '2099-01-01', tags: [tag] });
    }
    // Longer than the page waits before it asks again whether the list has changed.
    await expect(page.getByText(/^\W*13\W* of \W*33\W*$/)).toBeVisible({ timeout: 40_000 });
    await page.getByRole('button', { name: 'Next document' }).click();
    await opened(page, ids[10]);
    await expect(page.getByText(/^\W*14\W* of \W*33\W*$/)).toBeVisible();
    await page.getByRole('button', { name: 'Previous document' }).click();
    await opened(page, ids[9]);
    // The address can change while the page still has the previous controls.
    await expect(page.getByRole('button', { name: new RegExp(`^Copy the ID \\W*${ids[9]}`) })).toBeVisible();
    await expect(page.getByText(/^\W*13\W* of \W*33\W*$/)).toBeVisible();
    await page.getByRole('button', { name: 'Previous document' }).click();
    await opened(page, ids[8]);
    await expect(page.getByText(/^\W*12\W* of \W*33\W*$/)).toBeVisible();
  });

  test('goes on at the old place when a save moves the document', async ({ page, request }) => {
    const tag = await ownTag(request, ownStack(3));
    const ids = await openAt(page, request, tag, 4);
    await opened(page, ids[3]);
    await expect(page.getByText(/^\W*4\W* of \W*30\W*$/)).toBeVisible();
    // It moves behind the ninth one, which is still on the same page.
    const { created }: Document = await (await request.get(`api/documents/${ids[8]}/`)).json();
    await date(page).fill(created);
    await save(page).click();
    await expect(saved(page)).toBeVisible();
    // The page has the new list now.
    await expect
      .poll(async () => {
        const list = await request.get(`api/documents/?tags__id__all=${tag}&page_size=10&fields=id`);
        return (await list.json()).results.findIndex(({ id }: Document) => id === ids[3]);
      })
      .toBeGreaterThan(5);
    await page.waitForLoadState('networkidle');
    await page.getByRole('button', { name: 'Next document' }).click();
    await opened(page, ids[4]);
  });
});

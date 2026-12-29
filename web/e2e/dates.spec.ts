import type { Page } from '@playwright/test';
import { serverSettings } from '../dev/trash.ts';
import {
  asUser,
  beforeMidnight,
  documentCount,
  documentsOfServer,
  expect,
  messages,
  ownArchive,
  passMidnight,
  shownDocuments,
  test,
  withoutLiveConnection,
} from './test.ts';

/** The menus for the dates and for the owner (#149). `proxies/dates.spec.ts` compares the days with the real server. */
/** A name with the invisible marks that Fluent puts around its inserted parts. */
const marked = (name: string) => new RegExp(`^\\W*${name.split(/\W+/).join('\\W+')}\\W*$`);
const bar = (page: Page) => page.getByRole('region', { name: 'Filters' });
const menu = (page: Page, name: 'Dates' | 'Owner') =>
  bar(page).getByRole('button', { name: new RegExp(`^${name}`) });
const panel = (page: Page, name: 'Dates' | 'Owner') =>
  page.getByRole('dialog', { name: marked(`Filter: ${name}`) });
const part = (page: Page, name: 'Date' | 'Added') =>
  panel(page, 'Dates').getByRole('group', { name, exact: true });
const field = (page: Page, name: 'From' | 'To', of: 'Date' | 'Added' = 'Date') =>
  part(page, of).getByRole('textbox', { name, exact: true });
const period = (page: Page, of: 'Date' | 'Added' = 'Date') =>
  part(page, of).getByRole('button', { name: /Period$/ });
const entry = (page: Page, name: string) => page.getByRole('option', { name, exact: true });
/** The filters of the address, readable. */
const query = (page: Page) => decodeURIComponent(new URL(page.url()).search.replaceAll('+', ' ')).slice(1);
const patch = async (page: Page, id: number, data: object) =>
  expect((await page.request.patch(`api/documents/${id}/`, { data })).ok()).toBe(true);
const isoDay = (time: number) => new Date(time).toISOString().slice(0, 10);
const inWords = (day: string) =>
  new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeZone: 'UTC' }).format(new Date(day));

async function choosePeriod(page: Page, name: string, of: 'Date' | 'Added' = 'Date'): Promise<void> {
  await period(page, of).click();
  await entry(page, name).click();
}

test.beforeEach(({ page }) => ownArchive(page));

test('a similar search accepts dates without adding a conflicting query', async ({ page }) => {
  await page.goto('documents?more_like_id=101');
  await menu(page, 'Dates').click();
  await expect(field(page, 'From')).toBeVisible();
  await expect(period(page)).toHaveCount(0);
  await expect(period(page, 'Added')).toHaveCount(0);
  await field(page, 'From').fill('2/1/2026');
  await expect(page).toHaveURL(/created__date__gte=2026-02-01/);
  expect(query(page)).toContain('more_like_id=101');
  expect(query(page)).not.toContain('query=');
});

test.describe('the days', () => {
  test('from and to are both in the list, and half a day changes nothing', async ({ page }) => {
    const days = ['2026-01-31', '2026-02-01', '2026-02-28', '2026-03-01'];
    for (const [index, created] of days.entries()) await patch(page, 101 + index, { created });
    await page.goto('documents?id__in=101,102,103,104');
    await expect(page.locator('[data-document]')).toHaveCount(4);
    await menu(page, 'Dates').click();
    await field(page, 'From').pressSequentially('2/1');
    await page.waitForTimeout(800);
    expect(query(page)).toBe('id__in=101,102,103,104');
    await field(page, 'From').pressSequentially('/2026');
    await expect(page).toHaveURL(/created__date__gte=2026-02-01$/);
    await field(page, 'To').fill('2/28/2026');
    await expect(page).toHaveURL(/created__date__gte=2026-02-01&created__date__lte=2026-02-28$/);
    await expect.poll(() => shownDocuments(page)).toEqual([103, 102]);
    await page.keyboard.press('Escape');
    await expect(menu(page, 'Dates')).toContainText(/Feb 1, 2026\W* to \W*Feb 28, 2026/);
    await bar(page)
      .getByRole('button', { name: marked('Remove the filter: Dates') })
      .click();
    await expect(page.locator('[data-document]')).toHaveCount(4);
    expect(query(page)).toBe('id__in=101,102,103,104');
  });

  test('of the calendar apply at once, and each has a button for today and one to empty it', async ({
    page,
  }) => {
    await page.goto('documents?added__date__lte=2026-02-28');
    await menu(page, 'Dates').click();
    await expect(field(page, 'To', 'Added')).toHaveValue('02/28/2026');
    await part(page, 'Added')
      .getByRole('button', { name: marked('Show calendar: To') })
      .click();
    await page.getByRole('button', { name: /February 10, 2026/ }).click();
    expect(query(page)).toBe('added__date__lte=2026-02-10');
    await part(page, 'Added')
      .getByRole('button', { name: marked('Empty the field: To') })
      .click();
    expect(query(page)).toBe('');
    await expect(field(page, 'To', 'Added')).toHaveValue('');
    // The day of the server, and not the one of the browser in Auckland.
    await part(page, 'Date')
      .getByRole('button', { name: marked('From: today') })
      .click();
    expect(query(page)).toBe(`created__date__gte=${isoDay(Date.now())}`);
  });

  test('count when the menu closes right after the last key', async ({ page }) => {
    await page.goto('documents');
    await menu(page, 'Dates').click();
    await field(page, 'From').fill('2/1/2026');
    await page.keyboard.press('Escape');
    await expect(panel(page, 'Dates')).toHaveCount(0);
    await expect(page).toHaveURL(/\?created__date__gte=2026-02-01$/);
  });

  test('in the wrong order say so', async ({ page }) => {
    await page.goto('documents?created__date__gte=2026-02-02&created__date__lte=2026-02-01');
    await menu(page, 'Dates').click();
    await expect(part(page, 'Date')).toContainText('This day is before the first one, so no document fits.');
    await expect(documentCount(page)).toHaveText(/^\W*0\W* documents/);
  });
});

test.describe('a period', () => {
  test('shows its days before the choice, and has the same documents as these days', async ({ page }) => {
    const now = new Date();
    const [year, month] = [now.getUTCFullYear(), now.getUTCMonth()];
    const [first, last] = [isoDay(Date.UTC(year, month - 1, 1)), isoDay(Date.UTC(year, month, 0))];
    await patch(page, 101, { created: first });
    await patch(page, 102, { created: last });
    await patch(page, 103, { created: isoDay(Date.UTC(year, month, 1)) });
    await page.goto('documents');
    await menu(page, 'Dates').click();
    await period(page).click();
    await expect(entry(page, 'Previous month')).toContainText(
      new RegExp(`${inWords(first)}\\W* to \\W*${inWords(last)}`),
    );
    await entry(page, 'Previous month').click();
    expect(query(page)).toBe('query=created:"previous month"');
    await expect(part(page, 'Date')).toContainText(
      new RegExp(`${inWords(first)}\\W* to \\W*${inWords(last)}`),
    );
    const days = `created__date__gte=${first}&created__date__lte=${last}`;
    const { ids } = await documentsOfServer(page.request, days);
    expect(ids).toEqual(expect.arrayContaining([101, 102]));
    await expect.poll(async () => (await shownDocuments(page)).toSorted()).toEqual(ids.toSorted());
    await page.keyboard.press('Escape');
    await expect(menu(page, 'Dates')).toContainText('Previous month');
  });

  test('goes away with a day of the same part, and the other part stays', async ({ page }) => {
    await page.goto('documents');
    await menu(page, 'Dates').click();
    await choosePeriod(page, 'This year');
    await choosePeriod(page, 'Past 7 days', 'Added');
    await expect(part(page, 'Added')).toContainText(/Since \W*\w+ \d+, \d+(?:,| at) \d+:\d+/);
    expect(query(page)).toBe('query=created:"this year",added:[-1 week to now]');
    await field(page, 'From').fill('2/1/2026');
    await expect(page).toHaveURL(/created__date__gte=2026-02-01$/);
    expect(query(page)).toBe('query=added:[-1 week to now]&created__date__gte=2026-02-01');
    await expect(period(page)).toContainText('Any time');
    await expect(period(page, 'Added')).toContainText('Past 7 days');
    await choosePeriod(page, 'Yesterday');
    expect(query(page)).toBe('query=added:[-1 week to now],created:"yesterday"');
    await expect(field(page, 'From')).toHaveValue('');
    await expect(bar(page).getByRole('button', { name: /^Dates\W*2$/ })).toHaveCount(1);
  });

  test('stands beside a search, and the text field has only the words', async ({ page }) => {
    await page.goto(`documents?query=${encodeURIComponent('created:"this year",note')}`);
    const search = page.getByRole('combobox', { name: 'Full text' });
    await expect(search).toHaveValue('note');
    await search.fill('');
    await expect(page).toHaveURL(/\?query=created/);
    expect(query(page)).toBe('query=created:"this year"');
    await search.fill('delivery');
    await search.press('Enter');
    await expect(page).toHaveURL(/delivery/);
    expect(query(page)).toBe('query=created:"this year",delivery');
    // Any other text about a date stays where it was.
    await page.goto(`documents?query=${encodeURIComponent('created:[2020 to 2021]')}`);
    await expect(search).toHaveValue('created:[2020 to 2021]');
    await expect(bar(page).getByRole('button', { name: marked('Remove the filter: Dates') })).toHaveCount(0);
  });

  test('and the words of a query stay when the user changes another search beside it', async ({ page }) => {
    // Only the view of another program has both.
    const both = 'text=delivery&query=note,created:"this year"';
    await page.goto(`documents?${encodeURI(both)}`);
    const search = page.getByRole('searchbox', { name: 'Title and content' });
    await expect(search).toHaveValue('delivery');
    await expect(bar(page).getByRole('list', { name: 'More filters' })).toContainText('note');
    await search.fill('delivery note');
    await expect(page).toHaveURL(/text=delivery(?:\+|%20)note/);
    expect(query(page)).toContain('query=note,created:"this year"');
    await search.fill('');
    await expect(page).not.toHaveURL(/text=/);
    expect(query(page)).toBe('query=note,created:"this year"');
  });

  test('alone has the newest document first, and a chosen order wins', async ({ page }) => {
    const asked: (string | null)[] = [];
    page.on('request', (request) => {
      const { pathname, searchParams } = new URL(request.url());
      if (pathname.endsWith('/api/documents/') && searchParams.has('include_selection_data'))
        asked.push(searchParams.get('ordering'));
    });
    await page.goto(`documents?query=${encodeURIComponent('created:"this year"')}`);
    await expect(documentCount(page)).toContainText('with these filters');
    await page.goto(`documents?query=${encodeURIComponent('created:"this year"')}&sort=title`);
    await expect(documentCount(page)).toContainText('with these filters');
    await page.goto(`documents?query=${encodeURIComponent('created:"this year",note')}`);
    await expect(documentCount(page)).toContainText('with these filters');
    expect(asked).toEqual(['-created', 'title', null]);
  });

  test('and days for the same date are both in the menu, and nothing goes away without a click', async ({
    page,
  }) => {
    const both = 'created__date__gte=2026-02-01&query=created:"this year"';
    await page.goto(`documents?${encodeURI(both)}`);
    await menu(page, 'Dates').click();
    await expect(period(page)).toContainText('This year');
    await expect(field(page, 'From')).toHaveValue('02/01/2026');
    await expect(part(page, 'Date')).toContainText('The period and the days below count together.');
    await page.waitForTimeout(800);
    expect(query(page)).toBe(both);
  });

  test('works with the keys alone', async ({ page }) => {
    await page.goto('documents');
    await menu(page, 'Dates').focus();
    await page.keyboard.press('Enter');
    await expect(period(page)).toBeVisible();
    await page.keyboard.press('Tab');
    await expect(period(page)).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(entry(page, 'Any time')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    await expect(period(page)).toBeFocused();
    expect(query(page)).toBe('query=created:"yesterday"');
    await page.keyboard.press('Escape');
    await expect(menu(page, 'Dates')).toBeFocused();
  });
});

test.describe('the day of the server', () => {
  const at = (page: Page, time: string | Date, zone: string) =>
    Promise.all([
      page.clock.install({ time: new Date(time) }),
      asUser(page, { ofServer: { ...serverSettings, time_zone: zone } }),
    ]);

  test('counts, and the menu says so while it is another one here', async ({ page }) => {
    // It is March 11 in Auckland, and still March 10 in Kolkata.
    await at(page, '2026-03-10T17:00:00Z', 'Asia/Kolkata');
    await page.goto('documents');
    await menu(page, 'Dates').click();
    const words = panel(page, 'Dates').getByText(
      /The server counts the days in the time zone \W*Asia\/Kolkata/,
    );
    await expect(words).toContainText('Mar 10, 2026');
    await period(page).click();
    await expect(entry(page, 'Today')).toContainText('Mar 10, 2026');
    // Monday to Sunday, also for a language whose week begins on Sunday.
    await expect(entry(page, 'Previous week')).toContainText(/Mar 2, 2026\W* to \W*Mar 8, 2026/);
    await page.keyboard.press('Escape');
    // Half past six in the evening UTC is midnight there.
    await page.clock.runFor('01:45:00');
    await expect(words).toHaveCount(0);
    await period(page).click();
    await expect(entry(page, 'Today')).toContainText('Mar 11, 2026');
  });

  /** The stand-in server has no clock for tests. So this says what "today" means. */
  async function withDay(page: Page, first: string) {
    let day = first;
    await page.route(/\/api\/documents\/\?/, (route) => {
      const url = new URL(route.request().url());
      if (url.searchParams.get('query') !== 'created:"today"') return route.continue();
      url.searchParams.delete('query');
      url.searchParams.set('created__date__gte', day);
      url.searchParams.set('created__date__lte', day);
      return route.continue({ url: url.href });
    });
    return (next: string) => {
      day = next;
    };
  }

  async function openToday(page: Page, isLive = false) {
    for (const id of [101, 102]) await patch(page, id, { created: '2026-03-10' });
    for (const id of [103, 104, 105]) await patch(page, id, { created: '2026-03-11' });
    if (!isLive) await withoutLiveConnection(page);
    await at(page, beforeMidnight, 'UTC');
    const setDay = await withDay(page, '2026-03-10');
    await page.goto(`documents?query=${encodeURIComponent('created:"today"')}`);
    await expect.poll(() => shownDocuments(page)).toEqual([102, 101]);
    return setDay;
  }

  test('ends, and the list has the documents of the new one', async ({ page }) => {
    const setDay = await openToday(page);
    await passMidnight(page, () => setDay('2026-03-11'));
    await expect.poll(() => shownDocuments(page)).toEqual([105, 104, 103]);
  });

  test('ends while something is selected, and the list stays until the user wants the new one', async ({
    page,
  }) => {
    const setDay = await openToday(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('a');
    await expect(documentCount(page)).toHaveText(/^\W*2\W* of \W*2\W* selected$/);
    await passMidnight(page, () => setDay('2026-03-11'));
    const news = page.getByText(/The list still shows the documents of \W*Mar 10, 2026/);
    await expect(news).toBeVisible();
    expect(await shownDocuments(page)).toEqual([102, 101]);
    await expect(documentCount(page)).toHaveText(/^\W*2\W* of \W*2\W* selected$/);
    // "The whole list" would be another one on the server now.
    const changes = page.getByRole('region', { name: 'Change the selected documents' });
    await changes.getByRole('button', { name: 'Actions', exact: true }).click();
    await expect(page.getByRole('dialog', { name: 'Actions' }).locator('p')).toContainText(
      'the whole list is another one now',
    );
    await expect(page.getByRole('menuitem', { name: 'Delete …' })).toHaveAttribute('aria-disabled', 'true');
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Load the list again' }).click();
    await expect.poll(() => shownDocuments(page)).toEqual([105, 104, 103]);
    await expect(documentCount(page)).toHaveText(/^\W*3\W* of \W*3\W* selected$/);
    await expect(news).toHaveCount(0);
  });

  test('ends while something is selected, and a document changes before the page looks at its clock', async ({
    page,
  }) => {
    const say = await messages(page);
    const setDay = await openToday(page, true);
    await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
    await expect(documentCount(page)).toHaveText(/^\W*1\W* of \W*2\W* selected$/);
    await passMidnight(page, async () => {
      setDay('2026-03-11');
      say({ type: 'document_updated', data: { document_id: 103, modified: '2026-03-11T00:00:00Z' } });
      // The page puts messages together for 200 milliseconds, and then it would load the list.
      await page.clock.runFor(500);
      await page.waitForTimeout(500);
    });
    await expect(page.getByText(/The list still shows the documents of/)).toBeVisible();
    expect(await shownDocuments(page)).toEqual([102, 101]);
    await expect(documentCount(page)).toHaveText(/^\W*1\W* of \W*2\W* selected$/);
  });

  test('ends with the download dialog open for the whole list', async ({ page }) => {
    const setDay = await openToday(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('a');
    const changes = page.getByRole('region', { name: 'Change the selected documents' });
    await changes.getByRole('button', { name: 'Actions', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Download …' }).click();
    const dialog = page.getByRole('dialog', { name: /^Download/ });
    const send = dialog.getByRole('button', { name: 'Download' });
    await expect(send).toBeEnabled();
    await passMidnight(page, () => setDay('2026-03-11'));
    await expect(send).toBeDisabled();
    await expect(dialog).toContainText('the whole list is another one now');
  });

  test('ends while single documents are selected: they can still be changed', async ({ page }) => {
    const setDay = await openToday(page);
    await page.locator('[data-document="101"]').click({ position: { x: 3, y: 12 } });
    await expect(documentCount(page)).toHaveText(/^\W*1\W* of \W*2\W* selected$/);
    await passMidnight(page, () => setDay('2026-03-11'));
    await expect(page.getByText(/The list still shows the documents of/)).toBeVisible();
    const changes = page.getByRole('region', { name: 'Change the selected documents' });
    await changes.getByRole('button', { name: 'Actions', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Delete …' }).click();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Move to the trash' }).click();
    await expect.poll(() => shownDocuments(page)).toEqual([105, 104, 103]);
    await expect.poll(async () => (await page.request.get('api/documents/101/')).status()).toBe(404);
    expect((await page.request.get('api/documents/102/')).status()).toBe(200);
  });
});

test.describe('the owner', () => {
  const choice = (page: Page, name: string) =>
    panel(page, 'Owner').getByRole('radio', { name: marked(name) });
  const hide = (page: Page) =>
    panel(page, 'Owner').getByRole('checkbox', { name: 'Hide documents without an owner' });

  test('has one choice for each address of the API', async ({ page }) => {
    await page.goto('documents');
    await menu(page, 'Owner').click();
    await expect(choice(page, 'All documents')).toBeChecked();
    for (const [name, address, words] of [
      ['Mine', 'owner__id=1', 'Mine'],
      ['Shared with me', 'owner__id__none=1', 'Shared with me'],
      ['Shared by me', 'shared_by__id=1', 'Shared by me'],
      ['Without owner', 'owner__isnull=1', 'No owner'],
    ] as const) {
      await choice(page, name === 'Without owner' ? 'No owner' : name).check();
      expect(query(page)).toBe(address);
      await expect(menu(page, 'Owner')).toContainText(words);
      const { count } = await documentsOfServer(page.request, address);
      await expect(documentCount(page)).toHaveText(new RegExp(`^\\W*${count}\\W* documents? with`));
      await expect(hide(page)).toHaveCount(name === 'Shared with me' ? 1 : 0);
    }
    await choice(page, 'All documents').check();
    expect(query(page)).toBe('');
    await hide(page).press('Space');
    expect(query(page)).toBe('owner__isnull=0');
    await choice(page, 'Shared with me').check();
    expect(query(page)).toBe('owner__id__none=1&owner__isnull=0');
    await choice(page, 'Mine').check();
    expect(query(page)).toBe('owner__id=1');
  });

  test('can be several users', async ({ page }) => {
    await page.goto('documents');
    await menu(page, 'Owner').click();
    const owners = panel(page, 'Owner').getByRole('combobox', { name: 'Chosen owners' });
    for (const name of ['bert', 'Clara']) {
      await owners.fill(name);
      await page.getByRole('option', { name: new RegExp(name) }).click();
    }
    await expect.poll(() => query(page)).toBe('owner__id__in=2,3');
    // The open choices hide the rest of the menu.
    await page.keyboard.press('Escape');
    await expect(choice(page, 'Owner: bert, Clara Birch')).toBeChecked();
  });

  test('of the view of somebody else has the name, and never "Mine"', async ({ page }) => {
    await page.goto('documents?owner__id=2');
    await expect(menu(page, 'Owner')).toHaveText(/^Owner\W*bert\W*$/);
    await menu(page, 'Owner').click();
    await expect(choice(page, 'Owner: bert')).toBeChecked();
    await expect(choice(page, 'Mine')).not.toBeChecked();
    await choice(page, 'All documents').check();
    await expect(choice(page, 'Owner: bert')).toHaveCount(0);
  });

  test('is no list of users without the right to see them', async ({ page }) => {
    await asUser(page, { permissions: ['view_document', 'view_uisettings'] });
    await page.goto('documents?owner__id=2');
    await expect(menu(page, 'Owner')).toContainText(/Gone or private/);
    await menu(page, 'Owner').click();
    await expect(panel(page, 'Owner').getByRole('combobox')).toHaveCount(0);
    await choice(page, 'Shared with me').check();
    expect(query(page)).toBe('owner__id__none=1');
  });
});

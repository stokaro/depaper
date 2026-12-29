import type { Locator, Page } from '@playwright/test';
import { rightCode } from '../dev/profile.ts';
import { cutTexts, tooWide } from './rules.ts';
import {
  allDocuments,
  asUser,
  documentCount,
  documentsOfServer,
  expect,
  ownArchive,
  ownDocument,
  ownTrash,
  showAs,
  shownDocuments,
  test,
} from './test.ts';

const staysInWidth = (page: Page) =>
  expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

test('the list has cards, sorts and opens a document with a tap', async ({ page, request }) => {
  await page.goto('documents');
  await expect(documentCount(page)).toHaveText(allDocuments);
  // The keyboard of the phone must not cover the list at once.
  await expect(page.getByRole('searchbox', { name: 'Title and content' })).not.toBeFocused();
  await staysInWidth(page);
  await page.getByRole('button', { name: /^Order:/ }).tap();
  await page.getByRole('menuitemradio', { name: 'Title' }).tap();
  await expect(page).toHaveURL(/sort=title&reverse=1$/);
  const { ids } = await documentsOfServer(request, 'ordering=-title');
  await expect.poll(() => shownDocuments(page)).toEqual(ids);
  // A tap on the picture selects the document, and a tap on the title opens it.
  const first = page.locator('[data-document]').first();
  await first.tap({ position: { x: 40, y: 60 } });
  await expect(first).toHaveAttribute('aria-selected', 'true');
  await first
    .getByRole('link', { name: /^Open / })
    .first()
    .tap();
  await expect(page).toHaveURL(/\/documents\/\d+\/details$/);
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible();
});

test('filter buttons stay under the finger when the pager arrives', async ({ page }) => {
  let release = () => {};
  const held = new Promise<void>((done) => {
    release = done;
  });
  await page.route('**/api/documents/?*', async (route) => {
    await held;
    await route.fallback();
  });
  await page.goto('documents');
  const filters = page.getByRole('region', { name: 'Filters' });
  const tags = filters.getByRole('button', { name: /^Tags/ });
  const before = async () => {
    await filters.getByRole('button', { name: /^Filters/ }).tap();
    await expect(tags).toBeVisible();
    return tags.boundingBox();
  };
  const position = await before().finally(release);
  const pager = page.getByRole('group', { name: 'Pages of the list', exact: true });
  await expect(pager).toBeVisible();
  await expect(tags).toBeVisible();
  expect(await tags.boundingBox()).toEqual(position);
  await pager.getByRole('button', { name: 'Next page' }).tap();
  await expect(page).toHaveURL(/[?&]page=2\b/);
});

test('a long list of tags scrolls inside the menu and a tap applies the last tag', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await ownArchive(page);
  let last = 0;
  for (let number = 100; number < 300; number++) {
    const data = { name: `Zzz ${number}` };
    const response = await page.request.post('api/tags/', { data });
    expect(response.ok()).toBe(true);
    last = (await response.json()).id;
  }
  await page.goto('documents');
  const filters = page.getByRole('region', { name: 'Filters' });
  await filters.getByRole('button', { name: /^Filters/ }).tap();
  await filters.getByRole('button', { name: /^Tags/ }).tap();
  const menu = page.getByRole('dialog', { name: /Tags/ });
  await expect(menu).toBeInViewport({ ratio: 1 });
  const row = menu.getByRole('option').first();
  await expect(row).toBeVisible();
  await expect
    .poll(() =>
      row.evaluate((element) => {
        for (let area = element.parentElement; area; area = area.parentElement) {
          if (area.getAttribute('role') === 'dialog') break;
          if (area.scrollHeight <= area.clientHeight) continue;
          area.scrollTop = area.scrollHeight;
          if (area.scrollTop > 0) return true;
        }
        return false;
      }),
    )
    .toBe(true);
  // The list estimates row heights until it has drawn the last entries.
  const tag = menu.getByRole('option', { name: /Zzz 299/ });
  await expect(tag).toBeAttached();
  await tag.scrollIntoViewIfNeeded();
  await expect(tag).toBeInViewport();
  await expect(menu).toBeInViewport({ ratio: 1 });
  await tag.tap();
  await expect(page).toHaveURL(new RegExp(`[?&]tags__id__all=${last}$`));
  await staysInWidth(page);
});

test('a filter is chosen with a tap', async ({ page }) => {
  await page.goto('documents');
  const filters = page.getByRole('region', { name: 'Filters' });
  await filters.getByRole('button', { name: /^Filters/ }).tap();
  await filters.getByRole('button', { name: /^Tags/ }).tap();
  const menu = page.getByRole('dialog', { name: /Tags/ });
  await expect(menu).toBeInViewport({ ratio: 1 });
  // The keyboard of the phone must not cover the entries.
  await expect(menu.getByRole('searchbox')).not.toBeFocused();
  await menu.getByRole('searchbox').fill('warr');
  await menu.getByRole('option', { name: 'Warranty' }).tap();
  await expect(page).toHaveURL(/\?tags__id__all=8$/);
  await staysInWidth(page);
});

test('a period and an owner are chosen with taps', async ({ page }) => {
  await page.goto('documents');
  const filters = page.getByRole('region', { name: 'Filters' });
  await filters.getByRole('button', { name: /^Filters/ }).tap();
  await filters.getByRole('button', { name: /^Dates/ }).tap();
  const dates = page.getByRole('dialog', { name: /Dates/ });
  await expect(dates.getByRole('group', { name: 'Added' })).toBeVisible();
  await staysInWidth(page);
  await dates
    .getByRole('group', { name: 'Date' })
    .getByRole('button', { name: /Period$/ })
    .tap();
  await page.getByRole('option', { name: 'Previous year' }).tap();
  await expect(page).toHaveURL(/\?query=created/);
  await page.keyboard.press('Escape');
  await expect(dates).toHaveCount(0);
  await expect(filters.getByRole('button', { name: /^Dates/ })).toContainText('Previous year');
  await filters.getByRole('button', { name: /^Owner/ }).tap();
  await page.getByRole('radio', { name: 'Shared with me' }).tap();
  await expect(page).toHaveURL(/owner__id__none=1$/);
  await staysInWidth(page);
});

test('selected documents are changed with taps', async ({ page }) => {
  await ownArchive(page);
  await page.goto('documents?id__in=101,102,103');
  for (const id of [101, 102]) {
    await page.locator(`[data-document="${id}"]`).tap({ position: { x: 40, y: 60 } });
  }
  await expect(documentCount(page)).toHaveText(/2.*selected$/);
  const actions = page.getByRole('region', { name: 'Change the selected documents' });
  const openAction = async (name: string) => {
    await actions.getByRole('button', { name: 'Change', exact: true }).tap();
    await page.getByRole('menuitem', { name }).tap();
  };
  const isDone = page.getByRole('alertdialog').filter({ hasText: /change of \W*2\W* documents is done/ });

  await openAction('Tags');
  const menu = page.getByRole('dialog', { name: /^Change for the selected documents/ });
  await expect(menu).toBeInViewport({ ratio: 1 });
  // The keyboard of the phone must not cover the entries.
  await expect(menu.getByRole('searchbox')).not.toBeFocused();
  await menu.getByRole('option', { name: 'Car' }).tap();
  const apply = menu.getByRole('button', { name: 'Apply' });
  await expect(apply).toBeInViewport({ ratio: 1 });
  await staysInWidth(page);
  await apply.tap();
  const question = page.getByRole('alertdialog', { name: /^Change \W*2\W* documents\?$/ });
  await expect(question).toBeInViewport({ ratio: 1 });
  await question.getByRole('button', { name: 'Change' }).tap();
  await expect(isDone).toBeInViewport({ ratio: 1 });
  await isDone.getByRole('button', { name: 'Close' }).tap();

  await openAction('Custom fields');
  await menu.getByRole('option', { name: 'Contract number' }).tap();
  await menu.getByRole('button', { name: 'Apply' }).tap();
  const values = page.getByRole('dialog', { name: /^Change \W*2\W* documents\?$/ });
  await values.getByRole('textbox', { name: 'Contract number' }).fill('K-1');
  await values.getByRole('button', { name: 'Change' }).tap();
  await expect(isDone).toBeVisible();
  await isDone.getByRole('button', { name: 'Close' }).tap();

  await openAction('Owner and access');
  const access = page.getByRole('dialog', { name: /^Owner and access of/ });
  await access.getByRole('combobox', { name: 'Owner' }).fill('Clara');
  await page.getByRole('option', { name: /Clara/ }).tap();
  await staysInWidth(page);
  await access.getByRole('button', { name: 'Save' }).tap();
  await expect(isDone).toBeVisible();
  for (const [id, tags, fields, owner] of [
    [101, 1, 1, 3],
    [102, 1, 1, 3],
    [103, 0, 0, null],
  ] as const) {
    const stored = await (await page.request.get(`api/documents/${id}/`)).json();
    expect([stored.tags.length, stored.custom_fields.length, stored.owner]).toEqual([tags, fields, owner]);
  }
});

test('selected documents are downloaded, turned and joined with taps', async ({ page }) => {
  await ownArchive(page);
  await page.goto('documents?id__in=101,102,103');
  for (const id of [101, 102]) {
    await page.locator(`[data-document="${id}"]`).tap({ position: { x: 40, y: 60 } });
  }
  const actions = page.getByRole('region', { name: 'Change the selected documents' });
  const openAction = async (name: string) => {
    await actions.getByRole('button', { name: 'Change', exact: true }).tap();
    await page.getByRole('menuitem', { name }).tap();
  };
  await openAction('Download');
  const downloading = page.getByRole('dialog', { name: /^Download/ });
  await expect(downloading).toBeInViewport({ ratio: 1 });
  await staysInWidth(page);
  const file = page.waitForEvent('download');
  await downloading.getByRole('button', { name: 'Download' }).tap();
  expect((await file).suggestedFilename()).toBe('documents.zip');

  await openAction('Turn');
  const turning = page.getByRole('dialog', { name: /^Turn the pages of/ });
  await turning.getByRole('button', { name: 'Turn right' }).tap();
  await expect(turning).toBeInViewport({ ratio: 1 });
  await staysInWidth(page);
  await turning.getByRole('button', { name: 'Turn', exact: true }).tap();
  const turned = page.getByRole('alertdialog').filter({ hasText: /pages of \W*2\W* documents are turned/ });
  await turned.getByRole('button', { name: 'Close' }).tap();

  await openAction('Join');
  const joining = page.getByRole('dialog', { name: /^Join/ });
  const rows = joining.getByRole('row');
  const before = await rows.first().textContent();
  // A finger cannot drag a row while the list scrolls, so the buttons are the way.
  await rows.first().getByRole('button', { name: /down$/ }).tap();
  await expect(rows.nth(1)).toHaveText(before ?? '');
  await expect(joining).toBeInViewport({ ratio: 1 });
  await staysInWidth(page);
  await joining.getByRole('button', { name: 'Join', exact: true }).tap();
  const joined = page.getByRole('alertdialog').filter({ hasText: /has the pages of \W*2\W* documents/ });
  await expect(joined).toBeInViewport({ ratio: 1 });
});

test('the save buttons stay in reach while the fields scroll', async ({ page }) => {
  await page.goto(`documents/${ownDocument(3)}/details`);
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeInViewport({ ratio: 1 });
  await page.getByRole('combobox', { name: 'Tags' }).scrollIntoViewIfNeeded();
  await expect(save).toBeInViewport({ ratio: 1 });
});

test('the form keeps an entry while the preview is open', async ({ page }) => {
  await page.goto(`documents/${ownDocument(1)}/details`);
  await page.getByRole('textbox', { name: 'Title' }).fill('Typed on a phone');
  const sections = page.getByRole('navigation', { name: 'Sections of the document' });
  await sections.getByRole('link', { name: 'Preview' }).tap();
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeHidden();
  const sheet = page.getByRole('region', { name: /^Page \W*1\W*$/ });
  await expect(sheet.getByText('This page belongs to a synthetic document').first()).toBeVisible();
  const width = (await sheet.boundingBox())?.width ?? 0;
  expect(width).toBeGreaterThan(300);
  expect(width).toBeLessThanOrEqual(390);
  await staysInWidth(page);

  await sections.getByRole('link', { name: 'Details' }).tap();
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Typed on a phone');
  await page.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Typed on a phone');
  await staysInWidth(page);
});

test('all parts of the settings fit into the window, and one save with a tap stores them', async ({
  page,
}) => {
  const stored = await asUser(page, { settings: {} });
  await page.goto('settings');
  const part = (name: string) => page.getByRole('link', { name, exact: true });
  const fits = async (name: string) => {
    await expect(part(name)).toHaveAttribute('aria-current', 'page');
    await staysInWidth(page);
    expect([...(await tooWide(page)), ...(await cutTexts(page))]).toEqual([]);
    expect((await page.getByRole('banner').boundingBox())?.width).toBeLessThanOrEqual(390);
  };
  await fits('General');
  const save = page.getByRole('button', { name: 'Save', exact: true });
  await page.getByText('Show only the icons', { exact: true }).tap();
  await expect(save).toBeInViewport();
  await part('Documents').tap();
  await page.getByRole('button', { name: 'Save later' }).tap();
  await fits('Documents');
  await part('Permissions').tap();
  await fits('Permissions');
  await part('Notifications').tap();
  await fits('Notifications');
  await page.getByText('Tell me when a file could not be added').tap();
  await save.tap();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  expect(stored.settings).toEqual({ slim_sidebar: true, notifications: { consumer_failed: false } });
});

test('controls are large enough for a finger', async ({ page }) => {
  await page.goto(`documents/${ownDocument(2)}/details`);
  const title = page.getByRole('textbox', { name: 'Title' });
  await title.fill('Changed');
  for (const control of [title, page.getByRole('button', { name: 'Save', exact: true })]) {
    expect((await control.boundingBox())?.height).toBeGreaterThanOrEqual(43);
  }
});

test('a custom field is added, filled and taken away with taps', async ({ page, request }) => {
  const id = ownDocument(236);
  await page.goto(`documents/${id}/details`);
  await page.getByRole('button', { name: 'Add a field' }).tap();
  const list = page.getByRole('dialog', { name: 'Add a field' });
  await expect(list).toBeInViewport({ ratio: 1 });
  // The keyboard of the phone must not cover the list.
  await expect(list.getByRole('searchbox')).not.toBeFocused();
  await list.getByRole('option', { name: /^Contract number/ }).tap();
  await list.getByRole('option', { name: /^Amount/ }).tap();
  await expect(list.getByRole('option', { name: /^Amount/ })).toHaveCount(0);
  await page.touchscreen.tap(5, 300);
  await expect(list).toHaveCount(0);
  const amount = page.getByRole('textbox', { name: 'Amount', exact: true });
  await expect(amount).toBeInViewport();
  await expect(amount).not.toBeFocused();
  // The keyboard of an iPhone for numbers has no minus.
  await expect(amount).toHaveAttribute('inputmode', 'text');
  await amount.tap();
  await amount.pressSequentially('12.5');
  await page.getByRole('button', { name: /^Remove the field \W*Contract number/ }).tap();
  await expect(page.getByRole('textbox', { name: 'Contract number' })).toHaveCount(0);
  await staysInWidth(page);
  await page.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  const { custom_fields } = await (await request.get(`api/documents/${id}/`)).json();
  expect(custom_fields).toEqual([{ field: 8, value: 'EUR12.50' }]);
});

test('a document is shared with taps', async ({ page, request }) => {
  const id = ownDocument(237);
  await page.goto(`documents/${id}/details`);
  await page.getByRole('button', { name: 'Owner and access' }).tap();
  const dialog = page.getByRole('dialog', { name: /^Owner and access/ });
  const users = dialog
    .getByRole('group', { name: 'Who may see it' })
    .getByRole('combobox', { name: 'Users' });
  await users.tap();
  await users.pressSequentially('ber');
  await page.getByRole('option', { name: 'bert' }).tap();
  // The list stays open for another user. A tap beside it closes it.
  await page.touchscreen.tap(200, 90);
  await expect(page.getByRole('listbox')).toHaveCount(0);
  await expect(dialog.getByRole('row', { name: 'bert' })).toBeVisible();
  await staysInWidth(page);
  // The dialog is higher than the window, and scrolls to its buttons.
  await dialog.getByRole('button', { name: 'Save' }).tap();
  await expect(page.getByText(/^Access saved: /)).toBeVisible();
  const { permissions } = await (await request.get(`api/documents/${id}/?full_perms=true`)).json();
  expect(permissions.view.users).toEqual([2]);
});

test.describe('a field whose script did not load', () => {
  test.use({ expectedMessages: [/404|Failed to load|Load failed|dynamically imported/] });

  test('comes with a tap, and does not open the keyboard', async ({ page, request }) => {
    const id = ownDocument(269);
    const custom_fields = [{ field: 9, value: [] }];
    expect((await request.patch(`api/documents/${id}/`, { data: { custom_fields } })).ok()).toBe(true);
    await page.route('**/document-links-field*.js', (route) => route.fulfill({ status: 404 }));
    await page.goto(`documents/${id}/details`);
    const message = page.getByRole('alert').filter({ hasText: 'did not load' });
    await expect(message).toBeVisible();
    await page.unroute('**/document-links-field*.js');
    await message.getByRole('button', { name: 'Try again' }).tap();
    const links = page.getByRole('combobox', { name: 'Belongs to' });
    await expect(links).toBeVisible();
    await expect(links).not.toBeFocused();
  });
});

test('the trash works with taps', async ({ page }) => {
  await ownTrash(page, 3);
  await page.goto('trash');
  const row = (number: number) => page.getByRole('row', { name: new RegExp(`Old letter ${number}\\b`) });
  await expect(row(1)).toContainText(/30\W* days left/);
  await staysInWidth(page);
  await row(1)
    .getByRole('button', { name: /^Restore/ })
    .tap();
  await expect(row(1)).toHaveCount(0);
  await row(2).locator('label').tap();
  await page
    .getByRole('group', { name: 'Selected documents' })
    .getByRole('button', { name: 'Delete for good' })
    .tap();
  const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
  await expect(question).toContainText('Old letter 2');
  await question.getByRole('button', { name: 'Delete for good' }).tap();
  await expect(row(2)).toHaveCount(0);
  await expect(row(3)).toBeVisible();
});

test.describe('in a window of 360 pixels', () => {
  test.use({ viewport: { width: 360, height: 740 }, colorScheme: 'dark', locale: 'de-DE' });

  test('a note is written, looked at and deleted with taps, in German', async ({ page }) => {
    await ownArchive(page);
    await page.goto('documents/101/details');
    const sections = page.getByRole('navigation', { name: 'Bereiche des Dokuments' });
    await sections.getByRole('link', { name: /^Notizen/ }).tap();
    await page.getByRole('textbox', { name: 'Neue Notiz' }).tap();
    await page.getByRole('textbox', { name: 'Neue Notiz' }).fill('Beim **Amt** anrufen');
    await page.getByRole('radio', { name: 'Vorschau' }).tap();
    await expect(page.locator('strong').getByText('Amt')).toBeVisible();
    await page.getByRole('button', { name: 'Notiz hinzufügen' }).tap();
    await expect(page.locator('[data-note]')).toContainText('Beim Amt anrufen');
    expect(await tooWide(page)).toEqual([]);
    await sections.getByRole('link', { name: 'Verlauf' }).tap();
    await expect(page.getByRole('region', { name: 'Verlauf' }).getByText('Notiz hinzugefügt')).toBeVisible();
    await sections.getByRole('link', { name: /^Notizen/ }).tap();
    await page.getByRole('button', { name: /^Notiz löschen: / }).tap();
    await page.getByRole('alertdialog').getByRole('button', { name: 'Notiz löschen' }).tap();
    await expect(page.locator('[data-note]')).toHaveCount(0);
  });
});

test('the navigation can be arranged from the menu', async ({ page }) => {
  await ownArchive(page);
  await page.goto('dashboard');
  const menu = page.getByRole('button', { name: 'Open the navigation' });
  await menu.tap();
  await page.getByRole('button', { name: 'Arrange the navigation' }).tap();
  const dialog = page.getByRole('dialog', { name: 'Arrange the navigation' });
  await expect(dialog).toBeInViewport({ ratio: 1 });
  await staysInWidth(page);
  await dialog.getByText('Mail', { exact: true }).tap();
  await dialog.getByRole('button', { name: 'Close' }).tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(menu).toBeFocused();
  await menu.tap();
  const navigation = page.getByRole('dialog', { name: 'Main navigation' });
  await expect(navigation.getByRole('link', { name: 'Trash' })).toBeVisible();
  await expect(navigation.getByRole('link', { name: 'Mail' })).toHaveCount(0);
  await navigation.getByRole('link', { name: 'Documents', exact: true }).tap();
  await expect(navigation).toHaveCount(0);
  await expect(page.locator('[data-document]').first()).toBeInViewport();
});

test('the focus comes back to the button of the menu on a slow phone too', async ({ page }) => {
  await page.goto('dashboard');
  const menu = page.getByRole('button', { name: 'Open the navigation' });
  await menu.tap();
  // The menu gives the focus back in the next frame. The dialog is loaded and there before that.
  await page.evaluate(() => {
    window.requestAnimationFrame = (run) => window.setTimeout(run, 200, performance.now());
    window.cancelAnimationFrame = (frame) => window.clearTimeout(frame);
  });
  await page.getByRole('button', { name: 'Arrange the navigation' }).tap();
  await page
    .getByRole('dialog', { name: 'Arrange the navigation' })
    .getByRole('button', { name: 'Close' })
    .tap();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(menu).toBeFocused();
});

test('the closed menu asks for no numbers, and the open one shows them', async ({ page }) => {
  await ownArchive(page);
  const filter_rules = [{ rule_type: 0, value: 'bill' }];
  const view = await page.request.post('api/saved_views/', { data: { name: 'Bills', filter_rules } });
  const saved_views = { sidebar_views_visible_ids: [(await view.json()).id] };
  await page.request.post('api/ui_settings/', { data: { settings: { saved_views } } });
  let count = 0;
  page.on('request', (request) => {
    if (/documents\/counts|status_counts/.test(request.url())) count += 1;
  });
  await page.goto('dashboard');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await page.waitForTimeout(1500);
  expect(count).toBe(0);
  await page.getByRole('button', { name: 'Open the navigation' }).tap();
  await expect(page.getByRole('link', { name: /^Bills\W*\d+\W* documents?$/ })).toBeVisible();
  await staysInWidth(page);
});

test('a tap at the edge of a choice begins to type, although buttons are close to it', async ({ page }) => {
  await page.goto('attributes/customfields');
  await page.getByRole('button', { name: 'Payment', exact: true }).tap();
  const choice = page.getByRole('group', { name: 'Choices' }).getByRole('textbox').first();
  await expect(choice).toBeVisible();
  const box = await choice.locator('..').boundingBox();
  if (!box) throw new Error('The field has no box');
  for (const y of [box.y + 3, box.y + box.height - 3]) {
    await choice.blur();
    await page.touchscreen.tap(box.x + box.width / 2, y);
    await expect(choice).toBeFocused();
  }
});

test('a task opens with a tap, and has the time and the reason only then', async ({ page }) => {
  await ownArchive(page);
  await page.clock.install();
  await page.goto('tasks');
  const entry = page.locator('[data-task]').filter({ hasText: 'Bill of the garage.pdf' });
  await expect(entry).toContainText('Failed');
  await expect(entry).not.toContainText('The file is damaged');
  await staysInWidth(page);
  await entry.getByRole('button', { name: /^Details/ }).tap();
  await expect(entry).toContainText('The file is damaged');
  await expect(entry).toContainText('Added');
  await staysInWidth(page);
  // A tap just as the other groups arrive is ignored to protect the entry that has moved.
  await page.clock.runFor(500);
  await entry.getByRole('button', { name: /^Dismiss/ }).tap();
  await expect(entry).toHaveCount(0);
});

test('a user gets rights with taps, and "Save" is always in sight', async ({ page }) => {
  await ownArchive(page);
  await page.goto('usersgroups');
  await staysInWidth(page);
  await page.getByRole('button', { name: 'bert', exact: true }).tap();
  const dialog = page.getByRole('dialog', { name: 'Change the user' });
  const save = dialog.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeInViewport();
  const row = dialog.getByRole('row', { name: /^\W*Notes/ });
  await row.getByText('View', { exact: true }).tap();
  await expect(row.getByRole('checkbox', { name: /View\W*$/ })).toBeChecked();
  await staysInWidth(page);
  await expect(save).toBeInViewport();
  await save.tap();
  await expect(dialog).toHaveCount(0);
  const { user_permissions } = await (await page.request.get('api/users/2/')).json();
  expect(user_permissions).toContain('view_note');
});

test('a mail rule is created and changed with taps', async ({ page }) => {
  await ownArchive(page);
  await page.goto('mail');
  await staysInWidth(page);
  await page.getByRole('button', { name: 'New mail rule' }).tap();
  const dialog = page.getByRole('dialog', { name: 'New mail rule' });
  await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('Letters');
  await dialog.getByRole('combobox', { name: 'Mail account' }).fill('Home');
  await page.getByRole('option', { name: 'Home invoices' }).tap();
  await dialog.getByRole('button', { name: /^Mark it as read/ }).tap();
  await page.getByRole('option', { name: 'Delete the mail' }).tap();
  await expect(dialog.getByText(/^Depaper deletes the mail on the server/)).toBeVisible();
  const create = dialog.getByRole('button', { name: 'Create' });
  await expect(create).toBeInViewport();
  await staysInWidth(page);
  await create.tap();
  await expect(dialog).toHaveCount(0);

  // The notice about the new rule lies above the end of the page for some seconds.
  await page.getByRole('alertdialog').getByRole('button', { name: 'Close' }).tap();
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await expect(page.getByRole('row', { name: /Letters/ })).toContainText('Delete the mail');
  await page.getByRole('button', { name: /^Actions for \W*Letters/ }).tap();
  await page.getByRole('menuitem', { name: 'Processed mails' }).tap();
  await expect(page.getByText('This rule has not taken a mail yet.')).toBeVisible();
  await staysInWidth(page);
});

test('the lines of a log wrap, and fill the window', async ({ page }) => {
  await page.goto('logs');
  const lines = page.getByRole('region', { name: /^Lines of/ });
  await expect(lines.getByText('waiting for work')).toBeInViewport();
  await staysInWidth(page);
  expect(await lines.evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);
  // Only the lines scroll, and not the page around them too.
  const content = page.getByRole('main');
  expect(await content.evaluate((element) => element.scrollHeight - element.clientHeight)).toBeLessThan(2);
});

test('the second step of the sign-in is set up with taps', async ({ page }) => {
  await ownArchive(page);
  await page.goto('dashboard');
  await page.getByRole('button', { name: /your account/ }).tap();
  await page.getByRole('menuitem', { name: 'Your account' }).tap();
  const factor = page.getByRole('region', { name: 'Second step of the sign-in' });
  await factor.getByRole('button', { name: 'Set it up' }).tap();
  await expect(factor.getByRole('img')).toBeVisible();
  await staysInWidth(page);
  await factor.getByLabel('Code from the app').fill(rightCode);
  await factor.getByRole('button', { name: 'Turn it on' }).tap();
  await expect(factor.getByRole('listitem')).toHaveCount(10);
  await staysInWidth(page);
});

test('a workflow is changed with taps, and "Save" is always in sight', async ({ page }) => {
  await ownArchive(page);
  await page.goto('workflows');
  await staysInWidth(page);
  await page.getByRole('button', { name: /^Actions for \W*Letters of the bank/ }).tap();
  await page.getByRole('menuitem', { name: 'Edit' }).tap();
  const dialog = page.getByRole('dialog', { name: 'Edit workflow' });
  await dialog.getByRole('heading', { level: 4, name: /Remove\W*$/ }).tap();
  await dialog.getByRole('button', { name: /^Remove some/ }).tap();
  await page.getByRole('option', { name: 'Remove all' }).tap();
  await staysInWidth(page);
  const save = dialog.getByRole('button', { name: 'Save' });
  await expect(save).toBeInViewport();
  await save.tap();
  await expect(dialog).toHaveCount(0);
  const { results } = await (await page.request.get('api/workflows/')).json();
  expect(results[0].actions[1].remove_all_tags).toBe(true);
});

test.describe('in a window of 320 pixels', () => {
  test.use({ viewport: { width: 320, height: 640 }, locale: 'de-DE' });

  test('the custom fields and the buttons of a choice have enough room, in German', async ({ page }) => {
    await page.goto('attributes/customfields');
    await expect(page.getByRole('row').nth(1)).toBeVisible();
    // The table can scroll, so its last button could be out of sight although the page is not too wide.
    const area = page.getByRole('region', { name: 'Eigene Felder' });
    expect(await area.evaluate((element) => element.scrollWidth - element.clientWidth)).toBe(0);
    expect(await tooWide(page)).toEqual([]);
    await page.getByRole('button', { name: 'Payment', exact: true }).tap();
    const choices = page.getByRole('group', { name: 'Auswahl' });
    const field = await choices.getByRole('textbox').first().boundingBox();
    const remove = await choices
      .getByRole('button', { name: /entfernen/ })
      .first()
      .boundingBox();
    if (!field || !remove) throw new Error('A control has no box');
    expect(remove.y).toBeLessThan(field.y + field.height);
    expect(await tooWide(page)).toEqual([]);
  });
});

test.describe('while the keyboard is on the screen', () => {
  /** A usual keyboard takes so much of the window. */
  const free = 508;
  const lastField = (page: Page) => page.getByRole('combobox', { name: 'Tags' });
  /** Whether nothing covers the middle of it. */
  const isFree = (page: Page, name: string, role: 'button' | 'combobox') =>
    page.getByRole(role, { name, exact: true }).evaluate((element) => {
      const { left, top, width, height } = element.getBoundingClientRect();
      const there = document.elementFromPoint(left + width / 2, top + height / 2);
      return !!there && (element.contains(there) || there.contains(element));
    });

  /**
   * The fields whose text is covered while they have the focus, one after the other. WebKit scrolls a moment later,
   * and only until the line with the text is in sight, so a few pixels of the box can stay below the edge.
   */
  const coveredFields = (page: Page) =>
    page.locator('main').evaluate(async (main) => {
      const all = main.querySelectorAll<HTMLElement>(
        'input:not([type=hidden], [type=checkbox], [type=radio], [type=file]), textarea',
      );
      const fields = [...all].filter((field) => field.checkVisibility());
      const isFree = (field: HTMLElement) => {
        const { left, top, width, height } = field.getBoundingClientRect();
        return [-8, 8].every((away) => {
          const there = document.elementFromPoint(left + width / 2, top + height / 2 + away);
          return !!there && (field.contains(there) || there.contains(field));
        });
      };
      const covered: string[] = [];
      for (const field of fields) {
        field.focus();
        for (let frame = 0; frame < 60 && !isFree(field); frame++) await new Promise(requestAnimationFrame);
        if (!isFree(field)) covered.push(field.outerHTML.slice(0, 120));
      }
      return fields.length ? covered : ['no field'];
    });

  test('the field and the button to save are free in a browser that makes the window smaller', async ({
    page,
  }) => {
    await page.goto(`documents/${ownDocument(3)}/details`);
    await lastField(page).focus();
    await page.setViewportSize({ width: 390, height: free });
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeInViewport({ ratio: 1 });
    await expect.poll(() => isFree(page, 'Tags', 'combobox')).toBe(true);
    expect(await isFree(page, 'Save', 'button')).toBe(true);
    // Safari does not use `scroll-margin` when the next field gets the focus.
    expect(await coveredFields(page)).toEqual([]);
  });

  test.describe('after a refused save', () => {
    test.use({ expectedMessages: [/403/] });

    test('the reason and the button leave each field free', async ({ page }) => {
      const id = ownDocument(3);
      const reason =
        'The server does not take this change, because a person with the right to do so has to look at it.';
      await page.route(new RegExp(`/api/documents/${id}/(\\?.*)?$`), (route) =>
        route.request().method() === 'PATCH'
          ? route.fulfill({ status: 403, json: { detail: reason } })
          : route.fallback(),
      );
      await page.setViewportSize({ width: 390, height: free });
      await page.goto(`documents/${id}/details`);
      await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
      const save = page.getByRole('button', { name: 'Save', exact: true });
      await save.tap();
      await expect(page.getByRole('alert').filter({ hasText: reason })).toBeVisible();
      await expect(save).toBeInViewport({ ratio: 1 });
      expect(await coveredFields(page)).toEqual([]);
      // On its side, there is no room for the whole reason. It scrolls, and the button stays.
      await page.setViewportSize({ width: 844, height: 190 });
      await expect(save).toBeInViewport({ ratio: 1 });
      expect(await coveredFields(page)).toEqual([]);
    });
  });

  // A tablet and a phone on their side, and a phone with the settings.
  for (const [width, height] of [
    [1180, 400],
    [844, 190],
    [390, free],
  ] as const)
    test(`"Save" stays in a window of ${width} x ${height} pixels`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      for (const address of [`documents/${ownDocument(3)}/details`, 'settings', 'savedviews']) {
        await page.goto(address);
        const save = page.getByRole('button', { name: 'Save', exact: true });
        await expect(save, address).toHaveCount(1);
        await expect(save, address).toBeInViewport({ ratio: 1 });
        if (address !== 'savedviews') expect(await coveredFields(page), address).toEqual([]);
        await staysInWidth(page);
      }
    });

  test('they are free in a browser that only covers the page', async ({ page }) => {
    // Safari shows a part of the page then, and tells its place.
    await page.addInitScript(() => {
      const area = Object.assign(new EventTarget(), {
        height: innerHeight,
        offsetTop: 0,
        scale: 1,
        width: innerWidth,
      });
      Object.defineProperty(window, 'visualViewport', { value: area });
      Object.assign(window, {
        show: (values: object) => {
          Object.assign(area, values);
          area.dispatchEvent(new Event('resize'));
        },
      });
    });
    const show = (values: object) =>
      page.evaluate((all) => (window as unknown as { show: (values: object) => void }).show(all), values);
    await page.goto(`documents/${ownDocument(3)}/details`);
    const save = page.getByRole('button', { name: 'Save', exact: true });
    await expect(save).toBeVisible();
    const place = async () => Math.round((await save.boundingBox())?.y ?? 0);
    const before = await place();
    await lastField(page).focus();
    await show({ height: free, offsetTop: 120 });
    const frame = await page.locator('#root > div').boundingBox();
    expect([frame?.y, frame?.height]).toEqual([120, free]);
    const box = await save.boundingBox();
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(120 + free);
    await expect.poll(() => isFree(page, 'Tags', 'combobox')).toBe(true);
    // A notice stands at the end of the free part too.
    await page.getByRole('textbox', { name: 'Title' }).fill('Another title');
    await page.getByRole('button', { name: 'Save and go to list' }).tap();
    const notice = await page.getByRole('alertdialog').filter({ hasText: 'Saved' }).boundingBox();
    expect((notice?.y ?? 0) + (notice?.height ?? 0)).toBeLessThanOrEqual(120 + free);
    // The notice can come before the list.
    await expect(page).toHaveURL(/\/documents$/);
    await page.goBack();
    await expect(save).toBeVisible();
    // Two fingers make the page larger, and nothing in it moves for that.
    await show({ height: 844, offsetTop: 0 });
    expect(await place()).toBe(before);
    await show({ height: 300, offsetTop: 200, scale: 2.8 });
    expect(await place()).toBe(before);
  });
});

test('no field makes an iPhone enlarge the page', async ({ page }) => {
  for (const address of [
    'documents',
    `documents/${ownDocument(3)}/details`,
    `documents/${ownDocument(3)}/notes`,
    `documents/${ownDocument(3)}/preview`,
    'tasks',
    'settings',
    'attributes/tags',
  ]) {
    await page.goto(address);
    // These two have their fields behind a button.
    if (address.endsWith('preview')) await page.getByRole('button', { name: 'Find in the document' }).tap();
    if (address === 'tasks') await page.getByRole('button', { name: /^Filters/ }).tap();
    const fields = page
      .locator('main')
      .locator('input:not([type=checkbox], [type=radio], [type=file]), textarea');
    // On a page with sections, the fields of another one can be there and hidden.
    await expect(fields.locator('visible=true').first()).toBeVisible();
    const small = await fields.evaluateAll((all) =>
      all
        .filter((one) => Number.parseFloat(getComputedStyle(one).fontSize) < 16)
        .map((one) => one.outerHTML.slice(0, 120)),
    );
    expect(small, address).toEqual([]);
  }
});

test('two small cards have room beside each other at 360 pixels', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await showAs(page, 'smallCards');
  await page.goto('documents');
  const card = (index: number) => page.locator('[data-document]').nth(index);
  await expect(card(1)).toBeVisible();
  expect((await card(0).boundingBox())?.y).toBe((await card(1).boundingBox())?.y);
  await staysInWidth(page);
});

for (const [language, names] of [
  ['en-us', ['Save', 'Save and go to list', 'Discard changes']],
  ['de-de', ['Speichern', 'Speichern und zur Liste', 'Änderungen verwerfen']],
] as const)
  test(`the buttons to save need one line, ${language}`, async ({ page }) => {
    await asUser(page, { settings: { language } });
    await page.goto(`documents/${ownDocument(3)}/details`);
    const places = [];
    for (const name of names) {
      const button = page.getByRole('button', { name, exact: true });
      await expect(button).toBeInViewport({ ratio: 1 });
      const box = await button.boundingBox();
      places.push((box?.y ?? 0) + (box?.height ?? 0) / 2);
    }
    expect(Math.max(...places) - Math.min(...places)).toBeLessThan(2);
  });

test('a title in the trash has half of the smallest window', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await ownTrash(page, 3);
  await page.goto('trash');
  const row = page.getByRole('row', { name: /Old letter 1\b/ });
  const title = row.getByRole('rowheader');
  await expect(title).toBeVisible();
  expect((await title.boundingBox())?.width).toBeGreaterThanOrEqual(160);
  // The box for all rows and the title of the column stand in one line, right above the first row.
  const middle = async (part: Locator) => {
    const box = await part.boundingBox();
    return (box?.y ?? 0) + (box?.height ?? 0) / 2;
  };
  const head = page.getByRole('columnheader', { name: 'Title' });
  const all = page.getByRole('columnheader').first();
  expect(Math.abs((await middle(head)) - (await middle(all)))).toBeLessThan(2);
  expect((await row.boundingBox())?.y).toBeLessThan((await middle(head)) + 40);
  await expect(row.getByRole('button', { name: /^Restore/ })).toBeVisible();
  await staysInWidth(page);
  expect(await cutTexts(page)).toEqual([]);
});

for (const width of [320, 390])
  test(`the page is not wider than ${width} pixels with text of twice the size`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    for (const address of ['dashboard', 'documents', `documents/${ownDocument(3)}/details`]) {
      await page.goto(address);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await page.evaluate(() => {
        document.documentElement.style.fontSize = '200%';
      });
      await staysInWidth(page);
    }
  });

test.describe('the content begins high', () => {
  test.use({ viewport: { width: 390, height: 780 } });
  const top = async (part: Locator) => Math.round((await part.boundingBox())?.y ?? 0);

  test('the tasks, and their filters and actions are behind two buttons', async ({ page }) => {
    await ownArchive(page);
    await page.goto('tasks');
    const first = page.locator('[data-task]').first();
    await expect(first).toBeVisible();
    expect(await top(first)).toBeLessThanOrEqual(330);
    const filters = page.getByRole('button', { name: /^Filters/ });
    await expect(filters).toHaveAttribute('aria-expanded', 'false');
    await filters.tap();
    await page.getByRole('searchbox', { name: 'Search', exact: true }).fill('Rent');
    await expect(page).toHaveURL(/text=Rent/);
    await filters.tap();
    await expect(filters).toHaveText(/Filters \(\W?1\W?\)/);
    await expect(page.getByRole('searchbox', { name: 'Search', exact: true })).toHaveCount(0);
    await expect(page.locator('[data-task]')).toHaveCount(1);
    await page.getByRole('button', { name: 'Actions' }).tap();
    await page.getByRole('menuitem', { name: /^Select the shown ones/ }).tap();
    await expect(page.locator('[data-task]').getByRole('checkbox')).toBeChecked();
    await page.getByRole('button', { name: 'Actions' }).tap();
    await page.getByRole('menuitem', { name: /^Dismiss the selected ones/ }).tap();
    await expect(page.locator('[data-task]')).toHaveCount(0);
    await expect(page.getByRole('checkbox', { name: 'Keep the list up to date' })).toBeChecked();
    await staysInWidth(page);
  });

  test('a document, with all its buttons in one line', async ({ page }) => {
    await ownArchive(page);
    await page.goto('documents?id__in=101,102,103');
    await page
      .locator('[data-document]')
      .first()
      .getByRole('link', { name: /^Open / })
      .first()
      .tap();
    const title = page.locator('[data-field=title]');
    await expect(title).toBeVisible();
    await expect(page.getByText(/^\W?1\W? of \W?3\W?$/)).toBeVisible();
    expect(await top(title)).toBeLessThanOrEqual(260);
    for (const width of [390, 320]) {
      await page.setViewportSize({ width, height: 780 });
      const places = [];
      for (const name of [
        'Print',
        'Download',
        'Owner and access',
        'Actions',
        'Back to the list',
        'Next document',
      ]) {
        const box = await page.getByRole('button', { name, exact: true }).boundingBox();
        expect(box?.width, name).toBeGreaterThanOrEqual(24);
        places.push((box?.y ?? 0) + (box?.height ?? 0) / 2);
      }
      expect(Math.max(...places) - Math.min(...places), `${width}`).toBeLessThan(2);
      await staysInWidth(page);
    }
  });

  test('the preview, and its search comes with a tap', async ({ page }) => {
    await page.goto(`documents/${ownDocument(3)}/preview`);
    const sheet = page.locator('.page').first();
    await expect(sheet.locator('canvas')).toBeVisible();
    expect(await top(sheet)).toBeLessThanOrEqual(330);
    const tools = page.getByRole('toolbar', { name: 'Preview tools' });
    await expect(tools.getByRole('searchbox')).toHaveCount(0);
    await tools.getByRole('button', { name: 'Find in the document' }).tap();
    await expect(tools.getByRole('searchbox')).toBeFocused();
    await tools.getByRole('searchbox').fill('page');
    await expect(tools.getByRole('button', { name: 'Next match' })).toBeVisible();
    await staysInWidth(page);
  });

  test('the filter still applies after a quick tap to fold it', async ({ page }) => {
    await page.clock.install();
    await page.goto('tasks');
    const filters = page.getByRole('button', { name: /^Filters/ });
    await filters.tap();
    await page.clock.pauseAt(Date.now() + 1000);
    await page.getByRole('searchbox', { name: 'Search', exact: true }).fill('Rent');
    await filters.tap();
    await page.clock.resume();
    await expect(page).toHaveURL(/text=Rent/);
    await expect(page.locator('[data-task]')).toHaveCount(1);
  });

  test('the last section stays visible when its counts arrive', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 780 });
    let release = () => {};
    const wait = new Promise<void>((done) => {
      release = done;
    });
    await page.route('**/api/tasks/status_counts/**', async (route) => {
      await wait;
      await route.continue();
    });
    await page.goto('tasks?show=completed');
    const line = page.getByRole('navigation', { name: 'Tasks', exact: true });
    const open = line.locator('[aria-current=page]');
    await expect(open).toBeInViewport({ ratio: 1 }).finally(release);
    await expect(open).toHaveText(/\d/);
    await expect(open).toBeInViewport({ ratio: 1 });
  });

  test('the search of a PDF fits in German and can close again', async ({ browser }) => {
    const page = await browser.newPage({
      viewport: { width: 320, height: 780 },
      locale: 'de-DE',
      hasTouch: true,
    });
    try {
      await page.goto('documents/12/preview');
      await expect(page.locator('.page canvas').first()).toBeVisible();
      const tools = page.getByRole('toolbar', { name: 'Werkzeuge der Vorschau' });
      const open = tools.getByRole('button', { name: 'Im Dokument suchen' });
      await open.tap();
      const search = tools.getByRole('searchbox');
      await search.fill('page');
      await expect(tools.getByRole('button', { name: 'Nächster Treffer' })).toBeInViewport({ ratio: 1 });
      expect(await tools.evaluate((bar) => bar.scrollWidth <= bar.clientWidth)).toBe(true);
      await search.press('Escape');
      await expect(open).toBeFocused();
      await open.tap();
      await tools.getByRole('button', { name: 'Schließen' }).tap();
      await expect(open).toBeVisible();
      await staysInWidth(page);
    } finally {
      await page.close();
    }
  });

  test('a new number in a section does not move the line back', async ({ page }) => {
    let all = 100;
    await page.clock.install();
    await page.route('**/api/tasks/status_counts/**', async (route) => {
      const response = await route.fetch();
      all += 1;
      await route.fulfill({ json: { ...(await response.json()), all } });
    });
    await page.goto('tasks');
    const line = page.getByRole('navigation', { name: 'Tasks', exact: true });
    const open = line.locator('[aria-current=page]');
    await expect(open).toContainText('10');
    const before = await open.textContent();
    const place = await line.evaluate((element) => {
      element.scrollLeft = element.scrollWidth;
      return element.scrollLeft;
    });
    expect(place).toBeGreaterThan(20);
    await page.clock.runFor(5000);
    await expect(open).not.toHaveText(before ?? '');
    expect(await line.evaluate((element) => element.scrollLeft)).toBe(place);
  });

  test('the sections have one line, and the open one is in sight', async ({ page }) => {
    const isInSight = (link: Locator) =>
      link.evaluate((element) => {
        const { left, right } = element.getBoundingClientRect();
        return left >= 0 && right <= innerWidth;
      });
    for (const [address, label] of [
      [`documents/${ownDocument(3)}`, 'Sections of the document'],
      ['settings', 'Parts of the settings'],
      ['attributes', 'Attributes'],
    ] as const) {
      await page.goto(`${address}${address.startsWith('documents') ? '/metadata' : ''}`);
      const line = page.getByRole('navigation', { name: label });
      await expect(line.getByRole('link').first()).toBeAttached();
      expect((await line.boundingBox())?.height, address).toBeLessThan(70);
      expect(await isInSight(line.locator('[aria-current=page]')), address).toBe(true);
      // After a turn of the phone, even the last section must still be in sight.
      await page.setViewportSize({ width: 844, height: 390 });
      await expect(line.getByRole('link').first()).toBeVisible();
      await page.setViewportSize({ width: 320, height: 780 });
      await expect.poll(() => isInSight(line.locator('[aria-current=page]')), address).toBe(true);
      await page.setViewportSize({ width: 390, height: 780 });
      // The keyboard brings each one into sight.
      for (const link of await line.getByRole('link').all()) {
        await link.focus();
        await expect.poll(() => isInSight(link), address).toBe(true);
      }
      if (address.startsWith('documents')) {
        await page.setViewportSize({ width: 844, height: 390 });
        const first = line.getByRole('link').first();
        await first.focus();
        await expect(first).toBeFocused();
        await page.setViewportSize({ width: 320, height: 780 });
        // Let the resize observer choose between the active section and the focused link.
        await page.evaluate(
          () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
        );
        await expect(first).toBeFocused();
        await expect(first).toBeInViewport({ ratio: 1 });
        await page.setViewportSize({ width: 390, height: 780 });
      }
      await staysInWidth(page);
    }
  });
});

test('the list starts near its controls, even with three filters', async ({ page }) => {
  for (const search of ['', '?tags__id__all=8&correspondent__id__in=1&document_type__id__in=2']) {
    await page.goto(`documents${search}`);
    const first = page.locator('[data-document]').first();
    await expect(first).toBeVisible();
    expect((await first.boundingBox())?.y, search).toBeLessThanOrEqual(220);
    await expect(
      page.getByRole('button', { name: search ? /^Filters \(\W?3\W?\)/ : /^Filters$/ }),
    ).toBeVisible();
    await staysInWidth(page);
  }
});

test('the search comes back with a movement up and stays for the keyboard', async ({ page }) => {
  await page.goto('documents');
  await expect(page.locator('[data-document]').first()).toBeVisible();
  const search = page.getByRole('searchbox', { name: 'Title and content' });
  const main = page.getByRole('main');
  const move = (distance: number) => main.evaluate((element, by) => element.scrollBy(0, by), distance);
  await move(700);
  await expect(search).not.toBeInViewport();
  await move(-8);
  await expect(search).toBeInViewport({ ratio: 1 });
  await search.focus();
  await move(200);
  await expect(search).toBeFocused();
  await expect(search).toBeInViewport({ ratio: 1 });
  await page.getByRole('button', { name: /^Filters$/ }).tap();
  await move(150);
  await expect(page.getByRole('button', { name: /^Tags/ })).toBeInViewport({ ratio: 1 });
});

test('the number and the buttons stay in reach far down a German list', async ({ browser }) => {
  const page = await browser.newPage({
    viewport: { width: 320, height: 780 },
    locale: 'de-DE',
    hasTouch: true,
  });
  try {
    await page.goto('documents');
    const card = page.locator('[data-document]').nth(15);
    await card.tap({ position: { x: 40, y: 60 } });
    const clear = page.getByRole('button', { name: 'Auswahl aufheben', exact: true });
    const amount = page.getByText(/^(\W*)1\W* ausgewählt$/);
    for (const distance of [0, 340, -80]) {
      await page.getByRole('main').evaluate((element, by) => element.scrollBy(0, by), distance);
      await expect(amount).toBeInViewport({ ratio: 1 });
      await expect(clear).toBeInViewport({ ratio: 1 });
      await expect(page.getByRole('button', { name: 'Ändern', exact: true })).toBeInViewport({ ratio: 1 });
      await staysInWidth(page);
    }
    await clear.tap();
    await expect(amount).toHaveCount(0);
  } finally {
    await page.close();
  }
});

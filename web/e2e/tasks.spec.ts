import type { Locator, Page } from '@playwright/test';
import { dismissedTask } from '../dev/tasks.ts';
import { asUser, expect, ownArchive, test } from './test.ts';

/** The page of the background tasks (#173). dev/tasks.ts has the tasks. */

const entries = (page: Page) => page.locator('[data-task]');
const entry = (page: Page, name: string) => entries(page).filter({ hasText: name });
const group = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
const tab = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Tasks' }).getByRole('link', { name: new RegExp(`^\\W*${name}`) });
const button = (place: Page | Locator, name: string | RegExp) => place.getByRole('button', { name });
const search = (page: Page) => page.getByRole('searchbox', { name: 'Search', exact: true });
const question = (page: Page) => page.getByRole('alertdialog', { name: 'Dismiss these entries?' });
const choose = async (page: Page, menu: string, option: string) => {
  await button(page, new RegExp(`${menu}$`)).click();
  await page.getByRole('option', { name: option, exact: true }).click();
};
const shownIn = (page: Page, name: string) => group(page, name).locator('[data-task]');

test.beforeEach(({ page }) => ownArchive(page));

test('three groups stand below each other, and each one opens alone', async ({ page }) => {
  await page.goto('tasks');
  await expect(tab(page, 'All')).toHaveText(/39/);
  await expect(shownIn(page, 'Needs attention')).toHaveCount(5);
  await expect(shownIn(page, 'In progress')).toHaveCount(2);
  await expect(shownIn(page, 'Completed')).toHaveCount(10);
  // Somebody has dismissed this one.
  await expect(entry(page, 'Old bill.pdf')).toHaveCount(0);
  await page.getByRole('link', { name: /^Show all \W*32\W* completed/ }).click();
  await expect(page).toHaveURL(/tasks\?show=completed$/);
  await expect(entries(page)).toHaveCount(25);
  await button(page, 'Next page').click();
  await expect(entries(page)).toHaveCount(7);
  await expect(tab(page, 'Completed')).toHaveAttribute('aria-current', 'page');
  await tab(page, 'Needs attention').click();
  await expect(entries(page)).toHaveCount(5);
});

test('an entry says what happened, and leads to its document', async ({ page }) => {
  await page.goto('tasks');
  await expect(entry(page, 'Bill of the garage.pdf')).toContainText(/Failed.*The file is damaged/);
  await expect(entry(page, 'Bill of the garage.pdf').getByRole('link')).toHaveCount(0);
  const contract = entry(page, 'Contract of the house.docx');
  await expect(contract.getByRole('listitem')).toHaveText([
    'The deleted text is left out.',
    '2 comments are only in the text, and not on the pages.',
  ]);
  const copy = entry(page, 'Rent.pdf');
  await expect(copy).toContainText('File was there already');
  await expect(copy.getByRole('link')).toHaveAttribute('href', /documents\/\d+\/details$/);
  await expect(entry(page, 'Taxes.pdf').getByRole('link')).toHaveAttribute('href', /\/trash$/);
  const tags = entry(page, 'Change of tags');
  await expect(tags).toContainText(/Change of documents.*Web interface.*\W12\W* documents/);
  // The end of a task that still runs would be hidden too.
  const running = entry(page, 'Large scan.tiff');
  await expect(running).toContainText('Running');
  await expect(running.getByRole('checkbox')).toHaveCount(0);
  await expect(button(running, /^Dismiss/)).toHaveCount(0);

  await contract.getByRole('link', { name: 'Open the document' }).click();
  await expect(page).toHaveURL(/documents\/\d+\/details$/);
  await page.goBack();
  await expect(entries(page).first()).toBeVisible();
  await expect(contract).toHaveCount(0);
});

test('a file that came twice is marked once, and leads to both documents', async ({ page }) => {
  await page.goto('tasks?text=Scan+');
  await page.getByRole('link', { name: /^Show all \W*30/ }).click();
  await button(page, 'Next page').click();
  await expect(entries(page)).toHaveCount(5);
  await expect(page.getByText('File was there already')).toHaveCount(1);
  const copy = entry(page, 'Scan 30.pdf');
  await expect(copy).toContainText('File was there already');
  const [own, older] = [
    copy.getByRole('link', { name: 'Open the document', exact: true }),
    copy.getByRole('link', { name: 'Open the document that was there before' }),
  ];
  const hrefs = [await own.getAttribute('href'), await older.getAttribute('href')];
  expect(new Set(hrefs).size).toBe(2);
  await expect(entry(page, 'Scan 29.pdf').getByRole('link')).toHaveAttribute('href', hrefs[1] ?? '');
});

test('the details have the times and the data', async ({ page }) => {
  await page.goto('tasks');
  const rent = entry(page, 'Rent.pdf');
  const details = button(rent, /^Details of \W*Rent\.pdf/);
  await expect(details).toHaveAttribute('aria-expanded', 'false');
  await details.press('Enter');
  await expect(details).toHaveAttribute('aria-expanded', 'true');
  await expect(rent).toContainText(/Added.*Begun.*Ended.*ID of the task/);
  await expect(rent.getByRole('region', { name: 'Input' })).toContainText('"mime_type": "application/pdf"');
  await expect(rent.getByRole('region', { name: 'Result' })).toContainText('"error_type": "File"');
});

test('a search counts for all groups, begins with three letters, and Escape ends it', async ({ page }) => {
  const asked: string[] = [];
  page.on('request', (request) => {
    const { pathname, searchParams } = new URL(request.url());
    if (pathname.endsWith('/api/tasks/') && searchParams.has('name'))
      asked.push(searchParams.get('name') ?? '');
  });
  await page.goto('tasks');
  await search(page).pressSequentially('sc');
  await expect(entries(page)).toHaveCount(17);
  // Longer than the pause after which a longer text counts.
  await page.waitForTimeout(600);
  expect(asked).toEqual([]);
  await search(page).press('Enter');
  await expect(tab(page, 'All')).toHaveText(/\W31\W/);
  await search(page).pressSequentially('an 1');
  await expect(tab(page, 'All')).toHaveText(/\W10\W/);
  await expect(tab(page, 'Needs attention')).toHaveText(/\W0\W/);
  await expect(page).toHaveURL(/text=scan(?:\+|%20)1/);
  // Too short again, so the result of the longer text goes away.
  await search(page).fill('sc');
  await expect(tab(page, 'All')).toHaveText(/39/);
  await search(page).fill('scan');
  await expect(tab(page, 'All')).toHaveText(/\W31\W/);
  await search(page).press('Escape');
  await expect(tab(page, 'All')).toHaveText(/39/);
  await choose(page, 'Search in', 'Result');
  await search(page).fill('password');
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText('Fetching mail');
  await button(page, 'Remove all filters').click();
  await expect(entries(page)).toHaveCount(17);
});

test('a delayed search keeps the field selected after typing', async ({ page }) => {
  await page.clock.install();
  await page.goto('tasks');
  await expect(entries(page)).toHaveCount(17);
  await page.clock.pauseAt(Date.now() + 60_000);
  await search(page).fill('password');
  await choose(page, 'Search in', 'Result');
  await expect(page).toHaveURL(/in=result/);
  await page.clock.runFor(500);
  await page.clock.resume();
  await expect(page).toHaveURL(/text=password/);
  await expect(page).toHaveURL(/in=result/);
  await expect(entries(page)).toContainText('Fetching mail');
});

test('removing all filters cancels a search that has not reached the address yet', async ({ page }) => {
  await page.clock.install();
  await page.goto('tasks');
  await choose(page, 'Type', 'Import of a file');
  await expect(page).toHaveURL(/type=/);
  await page.clock.pauseAt(Date.now() + 60_000);
  await search(page).fill('password');
  await button(page, 'Remove all filters').click();
  await expect(page).toHaveURL(/\/tasks$/);
  await page.clock.runFor(500);
  await page.clock.resume();
  await expect(search(page)).toHaveValue('');
  await expect(entries(page)).toHaveCount(17);
  await expect(page).toHaveURL(/\/tasks$/);
});

test('a type without a task cannot be chosen', async ({ page }) => {
  await page.goto('tasks');
  await button(page, /Type$/).click();
  await expect(page.getByRole('option', { name: 'Emptying the trash' })).toHaveAttribute(
    'aria-disabled',
    'true',
  );
  await page.getByRole('option', { name: 'Change of documents' }).click();
  await expect(entries(page)).toHaveCount(1);
  // Each menu counts with the filter of the other one.
  await button(page, /Started by$/).click();
  await expect(page.getByRole('option', { name: 'Schedule' })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByRole('option', { name: 'Web interface' })).not.toHaveAttribute(
    'aria-disabled',
    'true',
  );
});

test('"Dismiss all" takes only what the filters find, and what had ended before the question', async ({
  page,
}) => {
  const sent: object[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/acknowledge/')) sent.push(request.postDataJSON());
  });
  await page.goto('tasks');
  await choose(page, 'Type', 'Import of a file');
  await expect(tab(page, 'All')).toHaveText(/\W35\W/);
  await button(page, /^Dismiss all \W*34/).click();
  await expect(question(page)).toContainText(/34\W* entries disappear/);
  await expect(question(page)).toContainText(/\W3\W* of them have failed/);
  await button(question(page), 'Cancel').click();
  expect(sent).toEqual([]);
  await button(page, /^Dismiss all/).click();
  await button(question(page), 'Dismiss').click();
  await expect(page.getByRole('alertdialog').filter({ hasText: /34\W* entries dismissed/ })).toBeVisible();
  expect(sent).toEqual([
    {
      all: true,
      filters: {
        acknowledged: false,
        task_type: 'consume_file',
        status: ['failure', 'revoked', 'success'],
        date_done_before: expect.any(String),
      },
    },
  ]);
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText('Large scan.tiff');
  await button(page, 'Remove all filters').click();
  await expect(shownIn(page, 'Needs attention')).toHaveCount(2);
  await expect(shownIn(page, 'Completed')).toHaveCount(1);
});

test('"Dismiss all" has a time also when nobody knows when the tasks have ended', async ({ page }) => {
  await page.route(/\/api\/tasks\/\?.*page_size=1(?:&|$)/, async (route) => {
    const answer = await (await route.fetch()).json();
    for (const task of answer.results) task.date_done = null;
    await route.fulfill({ json: answer });
  });
  const counted: (string | null)[] = [];
  page.on('request', (request) => {
    const { pathname, searchParams } = new URL(request.url());
    if (pathname.endsWith('/status_counts/') && searchParams.has('date_done_before'))
      counted.push(searchParams.get('date_done_before'));
  });
  await page.goto('tasks');
  await button(page, /^Dismiss all/).click();
  await expect.poll(() => counted).toEqual(['1970-01-01T00:00:00Z']);
});

test('one entry goes at once, and several only after a question', async ({ page }) => {
  await page.goto('tasks?show=needs_attention');
  await button(entry(page, 'Rent.pdf'), /^Dismiss/).press('Enter');
  await expect(entries(page)).toHaveCount(4);
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  // The keyboard goes on beside the entry that is gone.
  await expect(page.locator('[data-task] :focus')).toHaveCount(1);
  await button(page, /^Select the shown ones/).click();
  await entry(page, 'Fetching mail').getByRole('checkbox').press('Space');
  await button(page, /^Dismiss the selected ones \W*3/).click();
  await expect(question(page)).toContainText(/3\W* entries disappear.*3\W* of them have failed/);
  await button(question(page), 'Dismiss').click();
  await expect(entries(page)).toHaveCount(1);
  await expect(entries(page)).toContainText('Fetching mail');
  await expect(tab(page, 'Needs attention')).toHaveText(/\W1\W/);
});

/** Presses the button that is at this place now. */
async function pressAt(page: Page, { x, y }: { x: number; y: number }): Promise<void> {
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.up();
}
const middleOf = async (control: Locator) => {
  const box = await control.boundingBox();
  if (!box) throw new Error('The control is not there');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
};

test('a double click dismisses one entry, and not the one that comes to its place', async ({ page }) => {
  // The second press says that it came 300 milliseconds after the first one. The test itself needs longer.
  await page.addInitScript(() => {
    let first = 0;
    const setTime = (event: Event) => {
      if (first) Object.defineProperty(event, 'timeStamp', { value: first + 300 });
      first ||= event.timeStamp;
    };
    addEventListener('pointerdown', setTime, { capture: true });
  });
  await page.goto('tasks?show=needs_attention');
  await expect(entries(page)).toHaveCount(5);
  const place = await middleOf(button(entries(page).first(), /^Dismiss/));
  await pressAt(page, place);
  await expect(entries(page)).toHaveCount(4);
  await page.waitForTimeout(600);
  await pressAt(page, place);
  await page.waitForTimeout(600);
  await expect(entries(page)).toHaveCount(4);
});

test('a click at the moment when a new entry pushes the others down dismisses nothing', async ({ page }) => {
  await page.clock.install();
  await page.goto('tasks?show=needs_attention');
  await expect(entries(page)).toHaveCount(5);
  await page.route('**/api/tasks/?**', async (route) => {
    const response = await route.fetch();
    const { count, results, ...rest } = await response.json();
    const newest = { ...results[0], id: 9999, input_data: { filename: 'Just now.pdf' } };
    await route.fulfill({ response, json: { ...rest, count: count + 1, results: [newest, ...results] } });
  });
  const sent: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/acknowledge/')) sent.push(request.postData() ?? '');
  });
  const place = await middleOf(button(entries(page).first(), /^Dismiss/));
  // The clock of the page stands still, so for the page the click comes at the same moment as the entry.
  await page.clock.pauseAt(Date.now() + 60_000);
  await expect(async () => {
    await page.clock.runFor(10);
    await expect(entry(page, 'Just now.pdf')).toBeVisible({ timeout: 200 });
  }).toPass();
  await pressAt(page, place);
  await page.clock.runFor(500);
  expect(sent).toEqual([]);
  await pressAt(page, place);
  await expect.poll(() => sent).toEqual(['{"tasks":[9999]}']);
});

test('the list loads again, and an open and a selected entry stay', async ({ page }) => {
  await page.clock.install();
  let count = 0;
  page.on('request', (request) => {
    if (request.url().includes('/api/tasks/?')) count += 1;
  });
  await page.goto('tasks?show=needs_attention');
  await entry(page, 'Rent.pdf').getByRole('checkbox').press('Space');
  await button(entry(page, 'Taxes.pdf'), /^Details/).click();
  const before = count;
  await page.clock.runFor(10_500);
  await expect.poll(() => count).toBeGreaterThan(before + 1);
  await expect(entry(page, 'Rent.pdf').getByRole('checkbox')).toBeChecked();
  await expect(entry(page, 'Taxes.pdf').getByRole('region', { name: 'Input' })).toBeVisible();
  // Nothing on this page speaks by itself.
  await expect(page.getByRole('main').getByRole('status')).toHaveCount(0);
  await page.getByText('Keep the list up to date').click();
  const stopped = count;
  await page.clock.runFor(20_000);
  expect(count).toBe(stopped);
});

test('an address with the number of a task finds it, also after somebody has dismissed it', async ({
  page,
}) => {
  await page.goto(`tasks?task_id=${dismissedTask}`);
  await expect(entries(page)).toHaveCount(1);
  await expect(entry(page, 'Old bill.pdf')).toContainText('Dismissed');
  await expect(page).toHaveURL(new RegExp(`tasks\\?in=id&text=${dismissedTask}$`));
  await expect(search(page)).toHaveValue(dismissedTask);
  await expect(entries(page).getByRole('checkbox')).toHaveCount(0);
  await page.reload();
  await expect(entries(page)).toHaveCount(1);
  await button(page, 'Remove all filters').click();
  await expect(entries(page)).toHaveCount(17);
});

test('nobody without the right can dismiss anything', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_paperlesstask'] });
  await page.goto('tasks');
  await expect(entries(page)).toHaveCount(17);
  await expect(button(page, /^(?:Dismiss|Select the)/)).toHaveCount(0);
  await expect(entries(page).getByRole('checkbox')).toHaveCount(0);
  // This user may not see documents either.
  await expect(entries(page).getByRole('link')).toHaveCount(0);
});

test.describe('a server that does not answer', () => {
  test.use({ expectedMessages: [/status of 50\d|status of 400/] });

  test('leaves open whether the entries are gone, and says why it refuses', async ({ page }) => {
    await page.goto('tasks?show=needs_attention');
    await page.route('**/acknowledge/', (route) => route.fulfill({ status: 504 }));
    await button(entry(page, 'Rent.pdf'), /^Dismiss/).click();
    await expect(page.getByText(/nobody knows yet whether the entries are dismissed/).first()).toBeVisible();
    await expect(entries(page)).toHaveCount(5);
    await page.route('**/acknowledge/', (route) =>
      route.fulfill({ status: 400, json: { tasks: ['One of these tasks does not exist.'] } }),
    );
    // A click that comes so soon would be a double click.
    await button(entry(page, 'Rent.pdf'), /^Dismiss/).press('Enter');
    await expect(page.getByText('No entry was dismissed.').first()).toBeVisible();
  });
});

test('a skipped import explains the missing document on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const reason = 'A workflow skipped the import. The original is saved with the task.';
  await page.route('**/api/tasks/?**', async (route) => {
    const response = await route.fetch();
    const answer = await response.json();
    for (const task of answer.results) {
      if (task.input_data.filename === 'Bill of the garage.pdf') {
        task.status = 'success';
        task.result_data = { workflow_skipped: true, scan_original: true, reason };
      }
    }
    await route.fulfill({ response, json: answer });
  });
  await page.goto('tasks');
  const row = entry(page, 'Bill of the garage.pdf');
  await expect(row.getByRole('link', { name: 'Download original' })).toBeVisible();
  await expect(row.getByText(reason)).toBeVisible();
});

test('a failed stack offers its original for a retry only when the server allows it', async ({ page }) => {
  await page.route('**/api/tasks/?**', async (route) => {
    const response = await route.fetch();
    const answer = await response.json();
    for (const task of answer.results) {
      if (task.input_data.filename === 'Bill of the garage.pdf') {
        task.id = 910;
        task.result_data = {
          error_message: 'Some parts of the scan could not be imported.',
          scan_original: true,
        };
      }
    }
    await route.fulfill({ response, json: answer });
  });
  await page.goto('tasks?show=needs_attention');
  const link = page.getByRole('link', { name: 'Download original' });
  await expect(link).toHaveCount(1);
  await expect(link).toHaveAttribute('href', /\/api\/tasks\/910\/original\/$/);
  await expect(entry(page, 'Bill of the garage.pdf')).toContainText('Some parts of the scan');
  await link.focus();
  await expect(link).toBeFocused();
  const next = page.waitForEvent('download');
  await link.press('Enter');
  expect((await next).suggestedFilename()).toBe('stack.pdf');
});

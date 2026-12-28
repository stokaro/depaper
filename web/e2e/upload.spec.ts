import { randomUUID } from 'node:crypto';
import { createServer, request as forward } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Locator, Page } from '@playwright/test';
import { startRelay } from './relay.ts';
import { asUser, expect, liveAddress, ownUser, test, withoutLiveConnection } from './test.ts';

test.use({ expectedMessages: [/400|401|403|413|Failed to load|network|Load failed|access control/] });

const file = (name: string, content = `${name} ${Math.random()}`) => ({
  name,
  mimeType: 'application/pdf',
  buffer: Buffer.from(content),
});

const button = (page: Page) => page.getByRole('button', { name: 'Upload files' });
const panel = (page: Page) => page.getByRole('region', { name: 'Import status' });
const entry = (page: Page, name: string) => panel(page).getByRole('listitem').filter({ hasText: name });

async function choose(page: Page, files: ReturnType<typeof file>[]): Promise<void> {
  const chooser = page.waitForEvent('filechooser');
  await button(page).click();
  await (await chooser).setFiles(files);
}

/** Moves files over the window. A browser test cannot take them from the desktop. */
async function drag(target: Locator, types: string[], names: string[] = []) {
  const data = await target.page().evaluateHandle((fileNames) => {
    const transfer = new DataTransfer();
    for (const name of fileNames) {
      const type = name.endsWith('.png') ? 'image/png' : 'application/pdf';
      transfer.items.add(new File([name], name, { type }));
    }
    return transfer;
  }, names);
  for (const type of types) await target.dispatchEvent(type, { dataTransfer: data });
}

/** The names of the files that the server has got from this user, with each repetition. */
async function imported(page: Page, baseURL = ''): Promise<string[]> {
  const { user } = await (await page.request.get(`${baseURL}api/ui_settings/`)).json();
  const answer = await page.request.get(`${baseURL}api/tasks/?page_size=1000&owner=${user.id}`);
  const { results } = (await answer.json()) as { results: { input_data: { filename: string } }[] };
  return results.map(({ input_data }) => input_data.filename);
}

/** Holds files over the window. A browser repeats `dragover` all the time, and the sign goes away without it. */
async function hover(page: Page, names: string[]) {
  await expect(async () => {
    await drag(page.locator('main'), ['dragenter', 'dragover'], names);
    await expect(page.getByText('Drop the files to add them to the archive')).toBeVisible({ timeout: 500 });
  }).toPass();
}

test.beforeEach(async ({ context }) => {
  await ownUser(context);
});

test('import status opens even if no more scripts arrive after the file is chosen', async ({ page }) => {
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  await page.route('**/*.js', (route) => route.abort());
  await choose(page, [file('letter.pdf')]);
  await expect(entry(page, 'letter.pdf').getByRole('link')).toHaveText('letter');
  expect(await imported(page)).toEqual(['letter.pdf']);
});

test('of three files goes on when one is refused, and leads to the documents', async ({ page }) => {
  const sent: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith('/api/documents/post_document/')) sent.push(request.method());
  });
  await page.goto('dashboard');
  await choose(page, [file('one.pdf'), file('program.bin'), file('two.pdf')]);
  await expect(entry(page, 'program.bin')).toContainText('This type of file cannot be imported.');
  for (const name of ['one', 'two']) {
    await expect(entry(page, `${name}.pdf`).getByRole('link')).toHaveText(name);
  }
  expect(sent).toEqual(['POST', 'POST', 'POST']);
  await expect(panel(page).getByRole('status')).toHaveText(
    /^\W*0\W* in progress, \W*1\W* failed, \W*2\W* done$/,
  );

  // The failure calls for attention once. All results stay behind the bell.
  await expect(page.getByRole('alertdialog').getByText(/program.bin.* was not added/)).toBeVisible();
  await page.getByRole('button', { name: /^Notifications, .3. new/ }).click();
  const list = page.getByRole('dialog', { name: 'Notifications' });
  await expect(list.getByRole('link', { name: 'two' })).toBeVisible();
  await expect(list.getByText(/program.bin.* was not added/)).toBeVisible();
  await list.getByText('Details', { exact: true }).click();
  await expect(list).toContainText('/paperless/api/documents/post_document/ 400');
  await expect(list).toContainText('This type of file cannot be imported.');
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Notifications' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: /^\W*1\W* failed. Import status$/ })).toBeVisible();

  await entry(page, 'one.pdf').getByRole('link').click();
  await expect(page).toHaveURL(/\/documents\/\d+\/details$/);
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('one');
  await entry(page, 'program.bin')
    .getByRole('button', { name: /^Remove/ })
    .click();
  await expect(entry(page, 'program.bin')).toHaveCount(0);
  await panel(page).getByRole('button', { name: 'Remove finished' }).click();
  await expect(panel(page)).toHaveCount(0);
});

test('F6 leads to a message that appears later, and back', async ({ page, browserName }) => {
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await choose(page, [file('program.bin')]);
  const message = page.getByRole('alertdialog').filter({ hasText: 'program.bin' });
  await expect(message).toBeVisible();
  await page.getByRole('main').focus();
  const messages = page.getByRole('region', { name: /Messages/ });
  for (let step = 0; step < 6 && !(await messages.locator(':scope:focus-within').count()); step += 1) {
    await page.keyboard.press('F6');
  }
  await expect(messages.locator(':scope:focus-within')).toHaveCount(1);
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Tab' : 'Tab');
  await message.getByRole('button', { name: 'Close' }).focus();
  await page.keyboard.press('Enter');
  await expect(message).toHaveCount(0);
  await expect(page.locator(':focus')).toHaveCount(1);
});

test('the bell shows many results in steps', async ({ page }) => {
  await page.goto('dashboard');
  await choose(
    page,
    Array.from({ length: 120 }, (_, index) => file(`${index}.pdf`)),
  );
  await expect(panel(page).getByRole('status')).toHaveText(/\W120\W* done$/, { timeout: 50_000 });
  await page.getByRole('button', { name: /^Notifications/ }).click();
  const list = page.getByRole('dialog', { name: 'Notifications' });
  await expect(list.getByRole('listitem')).toHaveCount(50);
  await list.getByRole('button', { name: /^Show \W*50\W* more$/ }).press('Enter');
  await expect(list.getByRole('listitem')).toHaveCount(100);
  await list.getByRole('button', { name: /^Show \W*20\W* more$/ }).press('Enter');
  await expect(list.getByRole('listitem')).toHaveCount(120);
  await expect(list).toBeFocused();
});

test('gives the focus to the neighbor of a removed file', async ({ page }) => {
  await page.goto('dashboard');
  await choose(page, [file('a.pdf'), file('b.pdf'), file('c.pdf')]);
  await expect(panel(page).getByRole('link')).toHaveCount(3);
  const remove = (name: string) => entry(page, name).getByRole('button', { name: /^Remove/ });
  await remove('b.pdf').focus();
  await page.keyboard.press('Enter');
  // The newest file is at the top, so the next one is the oldest.
  await expect(remove('a.pdf')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(remove('c.pdf')).toHaveCount(1);
  await expect(panel(page).locator(':focus')).toHaveCount(1);
  await remove('c.pdf').focus();
  await page.keyboard.press('Enter');
  await expect(panel(page)).toHaveCount(0);
  await expect(page.getByRole('main')).toBeFocused();
});

for (const address of ['documents', 'documents/12/details', 'settings']) {
  test(`takes a file that is dropped on /${address}`, async ({ page }) => {
    await page.goto(address);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await hover(page, ['dropped.pdf']);
    await drag(page.locator('main'), ['drop'], ['dropped.pdf', 'other.pdf']);
    await expect(page.getByText('Drop the files to add them to the archive')).toHaveCount(0);
    for (const name of ['dropped', 'other']) {
      await expect(entry(page, `${name}.pdf`).getByRole('link')).toHaveText(name);
    }
  });
}

test('a picture that is dropped on an open PDF file is added, and the PDF file stays as it is', async ({
  page,
}) => {
  await page.goto('documents/12/details');
  await expect(page.locator('.page canvas').first()).toBeVisible();
  await drag(page.locator('main'), ['dragenter', 'dragover', 'drop'], ['photo.png']);
  await expect(entry(page, 'photo.png').getByRole('link')).toHaveText('photo');
  // PDF.js has an editor that puts dropped pictures on the page.
  await expect(page.locator('.annotationEditorLayer')).toHaveCount(0);
});

test('files that leave the window again are forgotten', async ({ page }) => {
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  const sign = page.getByText('Drop the files to add them to the archive');
  await drag(page.locator('main'), ['dragenter', 'dragover'], ['a.pdf']);
  await expect(sign).toBeVisible();
  await drag(page.locator('main'), ['dragleave'], ['a.pdf']);
  await expect(sign).toHaveCount(0);
  // Without any sign of the browser, the state ends by itself.
  await drag(page.locator('main'), ['dragover'], ['a.pdf']);
  await expect(sign).toBeVisible();
  await expect(sign).toHaveCount(0);
  await drag(page.locator('main'), ['dragover'], ['a.pdf']);
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect(sign).toHaveCount(0);
  // Something that moves inside of the page is no file.
  await drag(page.locator('main'), ['dragenter', 'dragover']);
  await expect(sign).toHaveCount(0);
  await expect(panel(page)).toHaveCount(0);
});

test('a folder brings all its files, also the ones of inner folders', async ({ page }) => {
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  await page.evaluate(() => {
    const asFile = (name: string) => ({
      isDirectory: false,
      name,
      file: (done: (file: File) => void) => done(new File([name], name)),
    });
    const asFolder = (name: string, entries: unknown[]) => ({
      isDirectory: true,
      name,
      // A browser returns at most 100 entries at once.
      createReader: () => ({
        readEntries: (done: (part: unknown[]) => void) => done(entries.splice(0, 100)),
      }),
    });
    const many = Array.from({ length: 120 }, (_, index) => asFile(`page ${index + 1}.pdf`));
    const broken = { ...asFile('locked.pdf'), file: (_: unknown, fail: () => void) => fail() };
    const entries = [asFile('.DS_Store'), asFolder('inner', [broken, ...many]), asFile('top.pdf')];
    const folder = asFolder('2026', entries);
    const event = new Event('drop', { bubbles: true, cancelable: true });
    const items = [{ kind: 'file', webkitGetAsEntry: () => folder, getAsFile: () => null }];
    Object.assign(event, { dataTransfer: { types: ['Files'], items } });
    document.querySelector('main')?.dispatchEvent(event);
  });
  await expect(panel(page).getByRole('listitem')).toHaveCount(121);
  await expect(panel(page).getByRole('status')).toHaveText(/\W*121\W* done$/, { timeout: 60_000 });
  await expect(entry(page, 'DS_Store')).toHaveCount(0);
  // A file that cannot be read does not stop the others, and the user gets to know it.
  await page.getByRole('button', { name: /^Notifications/ }).click();
  const notice = page.getByRole('dialog').getByRole('listitem').filter({ hasText: 'could not be read' });
  await notice.getByText('Details').click();
  await expect(notice).toContainText('locked.pdf');
});

test('many files leave the page and the server free for other work', async ({ page, browserName }) => {
  test.slow();
  // It is the same work in each browser. One of them shows that a thousand are possible.
  const many = browserName === 'chromium' ? 1000 : 300;
  await page.goto('documents');
  await expect(page.getByRole('row').nth(1)).toBeVisible();
  let lists = 0;
  page.on('request', (request) => {
    if (/\/api\/documents\/\?/.test(request.url())) lists += 1;
  });
  const start = Date.now();
  await choose(
    page,
    Array.from({ length: many }, (_, index) => file(`${index}.pdf`)),
  );
  await expect(panel(page).getByRole('status')).toHaveText(/\W(1,000|300)\W* done$/, { timeout: 150_000 });
  const seconds = (Date.now() - start) / 1000;
  test.info().annotations.push({ type: 'measured', description: `${seconds} s, ${lists} lists` });
  // Many documents come together, and the list loads once for all of them.
  expect(lists).toBeLessThan(seconds + 3);
});

test('the same file twice says that it is there already', async ({ page }) => {
  await page.goto('dashboard');
  await choose(page, [file('first.pdf', 'same content')]);
  await expect(entry(page, 'first.pdf')).toContainText('Done');
  await choose(page, [file('second.pdf', 'same content')]);
  await expect(entry(page, 'second.pdf')).toContainText(
    'The archive already has a document with the same content.',
  );
});

test('the import goes on while the user opens other pages', async ({ page }) => {
  await page.goto('dashboard');
  await choose(page, [file('damaged letter.pdf')]);
  await page.getByRole('navigation').getByRole('link', { name: 'Documents' }).click();
  await expect(entry(page, 'damaged letter.pdf').getByRole('progressbar')).toBeVisible();
  await expect(entry(page, 'damaged letter.pdf')).toContainText('damaged letter.pdf: the file is damaged');
  // A page that is loaded again does not show what is over, but it shows what is still open.
  // The import has to last longer than the page needs to load.
  await choose(page, [file('slow open.pdf')]);
  await expect(entry(page, 'slow open.pdf')).toBeVisible();
  await expect(entry(page, 'slow open.pdf').getByRole('progressbar')).toBeVisible();
  await page.reload();
  await expect(entry(page, 'slow open.pdf')).toBeVisible();
  await expect(entry(page, 'damaged letter.pdf')).toHaveCount(0);
  await expect(entry(page, 'slow open.pdf').getByRole('link')).toBeVisible();
});

/** Counts the questions about the tasks. */
function taskQuestions(page: Page): { count: number } {
  const questions = { count: 0 };
  page.on('request', (request) => {
    if (request.url().includes('/api/tasks/?')) questions.count += 1;
  });
  return questions;
}

test.describe('the live connection', () => {
  /** Waits for the first message, which every connection gets at once. */
  const isConnected = (page: Page) =>
    page.waitForEvent('websocket').then((socket) => socket.waitForEvent('framereceived'));

  test('brings each step and the result without a task request', async ({ page }) => {
    const questions = taskQuestions(page);
    const connected = isConnected(page);
    await page.goto('dashboard');
    await connected;
    // A request sent before the first live message can still be in flight.
    questions.count = 0;
    await choose(page, [file('slow steps.pdf')]);
    await expect(entry(page, 'slow steps.pdf')).toContainText('Its text is read');
    // A fifth is the transfer, and the rest is the work of the server.
    await expect(entry(page, 'slow steps.pdf').getByRole('progressbar')).toHaveAttribute(
      'aria-valuenow',
      '36',
    );
    await expect(entry(page, 'slow steps.pdf')).toContainText(
      /Its preview is made|Its date is looked up|Is stored/,
    );
    expect(questions.count).toBe(0);
    await expect(entry(page, 'slow steps.pdf').getByRole('link')).toHaveText('slow steps');
    await page.waitForTimeout(1500);
    expect(questions.count).toBe(0);
  });

  test('tells why a file was refused in the language of the user', async ({ page }) => {
    await page.request.post('api/ui_settings/', { data: { settings: { language: 'de' } } });
    const connected = isConnected(page);
    await page.goto('dashboard');
    await connected;
    const chooser = page.waitForEvent('filechooser');
    await page.getByRole('button', { name: 'Dateien hochladen' }).click();
    await (await chooser).setFiles([file('slow taken.pdf')]);
    const taken = page
      .getByRole('region', { name: 'Importstatus' })
      .getByRole('listitem')
      .filter({ hasText: 'slow taken.pdf' });
    await expect(taken).toContainText('Der Text wird gelesen');
    await expect(taken).toContainText('Ein anderes Dokument hat diese Archivnummer schon.');
  });

  test('uses the fallback when the connection has no import records', async ({ page }) => {
    await page.routeWebSocket(liveAddress, (socket) => socket.send(JSON.stringify({ type: 'heartbeat' })));
    await page.goto('dashboard');
    await choose(page, [file('earlier server.pdf')]);
    await expect(entry(page, 'earlier server.pdf').getByRole('link')).toHaveText('earlier server');
  });

  test('can break in the middle, and comes back', async ({ page }) => {
    const connections: { close: () => Promise<void> }[] = [];
    await page.routeWebSocket(liveAddress, (socket) => {
      socket.connectToServer();
      connections.push(socket);
    });
    const questions = taskQuestions(page);
    await page.goto('dashboard');
    await expect.poll(() => connections.length).toBe(1);
    await choose(page, [file('slow broken.pdf')]);
    await expect(entry(page, 'slow broken.pdf')).toContainText('Its text is read');
    await connections[0]?.close();
    await expect(entry(page, 'slow broken.pdf').getByRole('link')).toBeVisible();
    // The server is there all the time, so the page does not say anything about it.
    await expect(page.getByText('The server does not answer.')).toHaveCount(0);
    await expect.poll(() => connections.length).toBe(2);
    await page.waitForTimeout(2500);
    questions.count = 0;
    await page.waitForTimeout(3000);
    expect(questions.count).toBe(0);
    await choose(page, [file('slow again.pdf')]);
    await expect(entry(page, 'slow again.pdf')).toContainText('Its text is read');
  });

  test('is not needed', async ({ page }) => {
    // Some proxies do not let it through.
    await withoutLiveConnection(page);
    await page.goto('dashboard');
    await choose(page, [file('without.pdf'), file('taken without.pdf')]);
    await expect(entry(page, 'taken without.pdf').getByRole('progressbar')).toBeVisible();
    await expect(entry(page, 'taken without.pdf')).toContainText('Is read and stored');
    await expect(entry(page, 'taken without.pdf')).toContainText('the number is taken');
    await expect(entry(page, 'without.pdf').filter({ has: page.getByRole('link') })).toHaveCount(1);
  });
});

test('the import goes on when a question to the server never gets an answer', async ({ page }) => {
  // For example after a laptop has changed its network.
  let isSilent = false;
  const unanswered: string[] = [];
  await withoutLiveConnection(page);
  await page.addInitScript(() => {
    const limit = AbortSignal.timeout.bind(AbortSignal);
    AbortSignal.timeout = (milliseconds) => limit(milliseconds / 20);
  });
  await page.route(/api\/tasks|healthz/, async (route) => {
    if (!isSilent) return route.continue();
    unanswered.push(route.request().url());
  });
  await page.goto('dashboard');
  await choose(page, [file('silent.pdf')]);
  await expect(entry(page, 'silent.pdf')).toContainText('Waits for the server');
  isSilent = true;
  // The page gives up, looks whether the server is there, and gives up again.
  await expect(page.getByText('The server does not answer.')).toBeVisible();
  await expect.poll(() => unanswered.filter((address) => address.endsWith('healthz')).length).toBe(2);
  isSilent = false;
  await expect(entry(page, 'silent.pdf').getByRole('link')).toBeVisible();
  await expect(page.getByText('The server does not answer.')).toHaveCount(0);
});

test('the import goes on after a restart of the server', async ({ page }) => {
  await page.goto('dashboard');
  await choose(page, [file('interrupted.pdf')]);
  await expect(entry(page, 'interrupted.pdf').getByRole('link')).toBeVisible();
  await expect(panel(page).getByRole('listitem')).toHaveCount(1);
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
  await page.getByRole('button', { name: /^Notifications, .1. new/ }).click();
  const list = page.getByRole('dialog', { name: 'Notifications' });
  await expect(list.getByRole('listitem')).toHaveText(/interrupted.pdf.* is in the archive/);
});

test('files can be added on an address without HTTPS', async ({ browser, baseURL }) => {
  // An archive at home often has an address such as http://192.168.1.10:8000. A browser does not
  // offer everything to such a page. `localhost` is an exception, so a proxy gives the server another name.
  const { port, pathname: prefix } = new URL(baseURL ?? '');
  const proxy = createServer((request, response) => {
    const { url = '', method, headers } = request;
    const { pathname, search } = new URL(url);
    const target = { host: '127.0.0.1', port, path: pathname + search, method, headers };
    request.pipe(
      forward(target, (answer) => {
        response.writeHead(answer.statusCode ?? 502, answer.headers);
        answer.pipe(response);
      }),
    );
  });
  await new Promise<void>((resolve) => proxy.listen(0, '127.0.0.1', resolve));
  const server = `http://127.0.0.1:${(proxy.address() as AddressInfo).port}`;
  const context = await browser.newContext({ proxy: { server } });
  await context.addCookies([{ name: 'test_user', value: '99', url: 'http://archive.test/' }]);
  const page = await context.newPage();
  await page.goto(`http://archive.test${prefix}dashboard`);
  expect(await page.evaluate(() => [isSecureContext, 'randomUUID' in crypto])).toEqual([false, false]);
  await choose(page, [file('home.pdf')]);
  await expect(entry(page, 'home.pdf').getByRole('link')).toBeVisible();
  await context.close();
  proxy.close();
});

test('a file from another program of the same user appears, and one of another user does not', async ({
  page,
  context,
  playwright,
  baseURL,
}) => {
  await page.goto('dashboard');
  await expect(button(page)).toBeVisible();
  // Not the user of the other test files, whose pages would show this upload.
  const extraHTTPHeaders = { Cookie: 'test_user=98' };
  const other = await playwright.request.newContext({ extraHTTPHeaders, ...(baseURL && { baseURL }) });
  await other.post('api/documents/post_document/', { multipart: { document: file('secret.pdf') } });
  await context.request.post('api/documents/post_document/', { multipart: { document: file('scan.pdf') } });
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(entry(page, 'scan.pdf').getByRole('link')).toBeVisible();
  await expect(entry(page, 'secret.pdf')).toHaveCount(0);
  await other.dispose();
});

test.describe('a transfer', () => {
  /** Holds every upload until the test ends it. */
  async function holdUploads(page: Page) {
    const held: { end: (action: 'abort' | 'continue') => void }[] = [];
    await page.route('**/api/documents/post_document/', async (route) => {
      const action = await new Promise<'abort' | 'continue'>((end) => held.push({ end }));
      await (action === 'abort' ? route.abort('connectionreset') : route.continue());
    });
    return held;
  }

  test('asks before the tab is closed, and only then', async ({ page }) => {
    const held = await holdUploads(page);
    await page.goto('dashboard');
    await choose(page, [file('large.pdf')]);
    await expect(entry(page, 'large.pdf')).toContainText('Is sent');
    const question = page.waitForEvent('dialog');
    const closed = page.close({ runBeforeUnload: true });
    const dialog = await question;
    expect(dialog.type()).toBe('beforeunload');
    await dialog.dismiss();
    await closed;
    await expect.poll(() => held.length).toBe(1);
    held[0]?.end('continue');
    await expect(entry(page, 'large.pdf').getByRole('link')).toBeVisible();
    // Nothing is on its way now, so nobody is asked.
    const gone = page.waitForEvent('close');
    await page.close({ runBeforeUnload: true });
    await gone;
  });

  test('keeps the gateway status when the server may have received the file', async ({ page }) => {
    await page.route('**/api/documents/post_document/', (route) => route.fulfill({ status: 504 }));
    await page.goto('dashboard');
    await choose(page, [file('timeout.pdf')]);
    const message = page.getByRole('alertdialog').filter({ hasText: 'timeout.pdf' });
    await expect(message).toContainText('The connection was lost');
    await message.getByText('Details', { exact: true }).click();
    await expect(message).toContainText('/paperless/api/documents/post_document/ 504');
  });

  test('that is lost tells so and can be repeated', async ({ page }) => {
    const held = await holdUploads(page);
    await page.goto('dashboard');
    await choose(page, [file('lost.pdf')]);
    for (let attempt = 0; attempt < 2; attempt += 1) {
      await expect.poll(() => held.length).toBe(attempt + 1);
      held[attempt]?.end('abort');
    }
    await expect(entry(page, 'lost.pdf')).toContainText('it is still added only once');
    // Nobody knows whether the server has the file, so the message does not say that it was not added.
    await expect(page.getByRole('alertdialog')).toContainText(
      /The connection was lost while .*lost.pdf.* was/,
    );
    await entry(page, 'lost.pdf').getByRole('button', { name: 'Send it again' }).click();
    await expect.poll(() => held.length).toBe(3);
    held[2]?.end('continue');
    await expect(entry(page, 'lost.pdf').getByRole('link')).toBeVisible();
  });

  test.describe('whose connection breaks', () => {
    // The page comes from the address of the relay.
    test.use({ expectedMessages: [/request to|Failed to load|Load failed|NetworkError/] });
    const size = 20_000_000;

    test('in the middle is sent again by itself', async ({ page, baseURL }) => {
      const relay = await startRelay(baseURL ?? '');
      await page.goto(`${relay.address}dashboard`);
      relay.breakAfter(size / 2);
      await choose(page, [{ ...file('early.pdf'), buffer: Buffer.alloc(size, 'a') }]);
      await expect(entry(page, 'early.pdf')).toContainText('The connection is lost. It goes on by itself.');
      relay.repair();
      await expect(entry(page, 'early.pdf').getByRole('link')).toBeVisible();
      relay.close();
    });

    for (const [text, bytes] of [
      ['small', 20_000],
      ['large', size],
    ] as const) {
      test(`at the last byte of a ${text} file adds it once`, async ({ page, baseURL }) => {
        const relay = await startRelay(baseURL ?? '');
        await page.goto(`${relay.address}dashboard`);
        relay.breakAtNextEnd();
        const last = { ...file('last.pdf'), name: `last ${randomUUID()}.pdf` };
        await choose(page, [{ ...last, buffer: Buffer.alloc(bytes, last.name) }]);
        await expect(entry(page, last.name)).toContainText('The connection is lost.');
        relay.repair();
        await expect(entry(page, last.name).getByRole('link')).toBeVisible();
        await expect(panel(page).getByRole('listitem')).toHaveCount(1);
        expect(await imported(page, baseURL)).toEqual([last.name]);
        relay.close();
      });
    }

    test('adds each of two files with one name once', async ({ page, baseURL }) => {
      const relay = await startRelay(baseURL ?? '');
      await page.goto(`${relay.address}dashboard`);
      const isLost = relay.loseBrowserAfter(size / 2);
      const name = `scan ${randomUUID()}.pdf`;
      await choose(
        page,
        ['c', 'd'].map((letter) => ({ ...file(name), buffer: Buffer.alloc(size / 4, letter) })),
      );
      await isLost;
      relay.repair();
      await expect(panel(page).getByRole('link')).toHaveCount(2);
      await expect(panel(page).getByRole('listitem')).toHaveCount(2);
      expect(await imported(page, baseURL)).toEqual([name, name]);
      relay.close();
    });

    test('adds the file once also for a user who may not see tasks', async ({ page, baseURL }) => {
      const relay = await startRelay(baseURL ?? '');
      await asUser(page, { permissions: ['view_uisettings', 'view_document', 'add_document'] });
      await page.goto(`${relay.address}dashboard`);
      relay.breakAtNextEnd();
      await choose(page, [file('blind.pdf')]);
      await expect(entry(page, 'blind.pdf')).toContainText('The connection is lost.');
      relay.repair();
      await expect(entry(page, 'blind.pdf')).toContainText('The server has it.');
      expect(await imported(page, baseURL)).toEqual(['blind.pdf']);
      relay.close();
    });

    test('in a folder of small files imports none of them twice', async ({ page, baseURL }) => {
      const relay = await startRelay(baseURL ?? '');
      await page.goto(`${relay.address}dashboard`);
      const files = Array.from({ length: 60 }, (_, index) => {
        const name = `${index} ${randomUUID()}.pdf`;
        return { ...file(name), buffer: Buffer.alloc(20_000, name) };
      });
      let isLost = relay.loseBrowserAfter(400_000);
      await choose(page, files);
      for (const isLast of [false, true]) {
        await isLost;
        // As long as a server needs to start again.
        await page.waitForTimeout(1500);
        if (!isLast) isLost = relay.loseBrowserAfter(400_000);
        relay.repair();
      }
      const status = panel(page).getByRole('status');
      await expect(status).toHaveText(/^\W*0\W* in progress/, { timeout: 30_000 });
      // The connection was lost twice for some files. To send them again is safe.
      const again = panel(page).getByRole('button', { name: 'Send it again' });
      for (let left = await again.count(); left > 0; left -= 1) await again.first().click();
      await expect(status).toHaveText(/^\W*0\W* in progress, \W*0\W* failed, \W*60\W* done$/);
      const names = await imported(page, baseURL);
      expect(names.toSorted()).toEqual(files.map(({ name }) => name).toSorted());
      relay.close();
    });

    test('before the answer adds the file once', async ({ page, baseURL }) => {
      const relay = await startRelay(baseURL ?? '');
      const sent: string[] = [];
      page.on('request', (request) => {
        if (request.url().endsWith('/api/documents/post_document/')) sent.push(request.method());
      });
      await page.goto(`${relay.address}dashboard`);
      const hasLeft = relay.muteAfter(size);
      await choose(page, [{ ...file('late.pdf'), buffer: Buffer.alloc(size, 'b') }]);
      await hasLeft;
      // The server has the file and works on it, but the browser does not know that.
      await page.waitForTimeout(500);
      relay.breakOff();
      await expect(entry(page, 'late.pdf')).toContainText('The connection is lost.');
      relay.repair();
      await expect(entry(page, 'late.pdf').getByRole('link')).toBeVisible();
      await expect(panel(page).getByRole('listitem')).toHaveCount(1);
      expect(sent).toHaveLength(2);
      expect(await imported(page, baseURL)).toEqual(['late.pdf']);
      relay.close();
    });
  });

  test('has the whole file, also when the request waits and the browser frees memory', async ({ page }) => {
    let requests = 0;
    await page.route('**/api/documents/post_document/', async (route) => {
      requests += 1;
      await page.requestGC();
      await route.continue();
    });
    await page.goto('dashboard');
    await choose(page, [file('one.pdf'), file('two.pdf'), file('three.pdf')]);
    await expect(panel(page).getByRole('link')).toHaveCount(3);
    expect(requests).toBe(3);
  });

  for (const times of [1, 2]) {
    test(`that loses the bytes of the file ${times}x never ends with an empty document`, async ({
      page,
      baseURL,
    }) => {
      await page.addInitScript((losses) => {
        const { send } = XMLHttpRequest.prototype;
        let left = losses;
        XMLHttpRequest.prototype.send = function (form) {
          if (form instanceof FormData && left > 0) {
            left -= 1;
            form.set('document', new File([], 'cut.pdf'));
          }
          send.call(this, form);
        };
      }, times);
      await page.goto('dashboard');
      await choose(page, [file('cut.pdf')]);
      if (times === 2) {
        await expect(entry(page, 'cut.pdf')).toContainText('The browser did not send the whole file');
        expect(await imported(page, baseURL)).toEqual([]);
        await panel(page).getByRole('button', { name: 'Send it again' }).click();
      }
      await expect(entry(page, 'cut.pdf').getByRole('link')).toHaveText('cut');
      expect(await imported(page, baseURL)).toEqual(['cut.pdf']);
    });
  }

  test('that is too large for a proxy says so', async ({ page }) => {
    await page.route('**/api/documents/post_document/', (route) =>
      route.fulfill({ status: 413, contentType: 'text/html', body: '<h1>413 Request Entity Too Large</h1>' }),
    );
    await page.goto('dashboard');
    await choose(page, [file('huge.pdf')]);
    await expect(entry(page, 'huge.pdf')).toContainText('larger than the server or its proxy allows');
  });

  test('goes on after the user has signed in again', async ({ page }) => {
    // The last question of the start. One that comes later would notice the end of the session before the file.
    const isStarted = page.waitForResponse(/status_counts/);
    await page.goto('dashboard');
    await expect(button(page)).toBeVisible();
    await isStarted;
    await page.route('**/api/**', (route) => route.fulfill({ status: 401, json: {} }));
    await choose(page, [file('patient.pdf')]);
    const dialog = page.getByRole('alertdialog', { name: 'You are signed out' });
    await expect(dialog).toContainText('go on by themselves after the sign-in');
    // There was no change that the user has to save.
    await expect(dialog).not.toContainText('not saved');
    await page.unroute('**/api/**');
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await expect(dialog).toHaveCount(0);
    await expect(page.getByText('You are signed in again.', { exact: true })).toBeVisible();
    await expect(entry(page, 'patient.pdf').getByRole('link')).toBeVisible();
  });
});

test('a user without the right has no button, and a dropped file does nothing', async ({ page }) => {
  await asUser(page, { permissions: ['view_uisettings', 'view_document'] });
  await page.goto('documents');
  await expect(page.getByRole('row').nth(1)).toBeVisible();
  await expect(button(page)).toHaveCount(0);
  await drag(page.locator('main'), ['dragenter', 'dragover'], ['a.pdf']);
  await expect(page.getByText('Drop the files to add them to the archive')).toHaveCount(0);
  const isStopped = await page.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(['a'], 'a.pdf'));
    const init = { bubbles: true, cancelable: true, dataTransfer: data };
    return ['dragover', 'drop'].map((type) => !document.body.dispatchEvent(new DragEvent(type, init)));
  });
  expect(isStopped).toEqual([true, true]);
  await expect(panel(page)).toHaveCount(0);
});

test('a user who may not see tasks learns that the server has the file', async ({ page }) => {
  const asked: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('/api/tasks/')) asked.push(request.url());
  });
  await asUser(page, { permissions: ['view_uisettings', 'view_document', 'add_document'] });
  await page.goto('dashboard');
  await choose(page, [file('blind.pdf')]);
  await expect(entry(page, 'blind.pdf')).toContainText('The server has it. You may not see how it goes on.');
  expect(asked).toEqual([]);
});

test('messages can be switched off in the preferences', async ({ page }) => {
  await asUser(page, { settings: { notifications: { consumer_success: false, consumer_failed: 'false' } } });
  await page.goto('dashboard');
  await choose(page, [file('quiet.pdf'), file('quiet.bin')]);
  await expect(panel(page).getByRole('status')).toHaveText(/\W*1\W* failed, \W*1\W* done$/);
  await expect(page.getByRole('button', { name: 'Notifications', exact: true })).toBeVisible();
  await expect(page.getByRole('alertdialog')).toHaveCount(0);
});

test('the button and the list work with the keyboard and on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await page.goto('documents/12/details');
  const chooser = page.waitForEvent('filechooser');
  await button(page).focus();
  await page.keyboard.press('Enter');
  await (await chooser).setFiles([file('phone.pdf')]);
  await expect(entry(page, 'phone.pdf').getByRole('link')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);

  const fold = panel(page).getByRole('button', { name: /^Close the list/ });
  await fold.focus();
  await page.keyboard.press('Enter');
  await expect(panel(page)).toHaveCount(0);
  const open = page.getByRole('button', { name: 'Import status' });
  await expect(open).toBeFocused();
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeInViewport();
  await page.keyboard.press('Enter');
  await expect(entry(page, 'phone.pdf')).toBeVisible();
  // A new file opens the list again.
  await fold.click();
  await choose(page, [file('second.pdf')]);
  await expect(entry(page, 'second.pdf')).toBeVisible();
});

test.describe('in a window of 320 pixels', () => {
  test.use({ viewport: { width: 320, height: 640 } });
  test('a message covers neither the heading nor the panel', async ({ page }) => {
    await page.goto('dashboard');
    await choose(page, [file('program.bin')]);
    const message = page.getByRole('alertdialog').filter({ hasText: 'program.bin' });
    await expect(entry(page, 'program.bin')).toContainText('Failed');
    const place = async (target: Locator) => {
      const { y, height } = (await target.boundingBox()) ?? { y: 0, height: 0 };
      return { top: y, bottom: y + height };
    };
    const heading = await place(page.getByRole('heading', { level: 1 }));
    // It moves into its place.
    await expect.poll(async () => (await place(message)).top).toBeGreaterThan(heading.bottom);
    expect((await place(message)).bottom).toBeLessThanOrEqual((await place(panel(page))).top);
    await panel(page)
      .getByRole('button', { name: /^Close the list/ })
      .click();
    await expect(panel(page)).toHaveCount(0);
    expect((await place(message)).top).toBeGreaterThan(heading.bottom);
  });
});

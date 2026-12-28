import { type APIRequestContext, type BrowserContext, expect, type Page, test } from '@playwright/test';
import { WebSocket as Client } from 'ws';
import { createPdf } from '../dev/pdf.ts';
import { kill, limited, start as startServer } from './server.ts';
import { newUser, signIn } from './users.ts';

/** The live connection behind each proxy, see docs/live-connection.md. */
const direct = 'http://localhost:9480';
const places = [
  { name: 'without a proxy', base: direct },
  ...Object.entries({ nginx: 9443, traefik: 9453, caddy: 9463 }).flatMap(([proxy, port]) => [
    { name: `${proxy}, a host`, base: `https://localhost:${port}` },
    { name: `${proxy}, a path`, base: `https://localhost:${port + 1}/paperless` },
    { name: `${proxy}, a path that it removes`, base: `https://localhost:${port + 2}/paperless` },
  ]),
];
const rights = ['view_uisettings', 'add_document', 'view_document', 'view_paperlesstask'];

const pdf = (name: string) => ({
  name: `${name}.pdf`,
  mimeType: 'application/pdf',
  buffer: Buffer.from(createPdf(name, 'Alder & Finch', 1)),
});
const choose = (page: Page, name: string) =>
  page
    .locator('input[type=file]')
    .first()
    .setInputFiles([pdf(name)]);
const entry = (page: Page, name: string) =>
  page
    .getByRole('region', { name: 'Import status' })
    .getByRole('listitem')
    .filter({ hasText: `${name}.pdf` });
const liveAddress = (base: string) => `${base.replace(/^http/, 'ws')}/ws/status/`;
const panelAddress = (base: string) => `${liveAddress(base)}?imports=1`;

/** Signs in and returns what arrives through the live connections of the page. */
async function open(page: Page, request: APIRequestContext, base: string) {
  const messages: { type: string; data: Record<string, unknown> }[] = [];
  const connections = { opened: [] as string[], closed: 0 };
  page.on('websocket', (socket) => {
    connections.opened.push(socket.url());
    socket.on('framereceived', ({ payload }) => messages.push(JSON.parse(String(payload))));
    socket.on('close', () => {
      connections.closed += 1;
    });
  });
  const user = await newUser(request, base, rights);
  await page.goto(`${base}/dashboard`);
  await signIn(page, user);
  await expect.poll(() => messages.map(({ type }) => type)).toContain('heartbeat');
  expect(connections.opened).toEqual([panelAddress(base)]);
  expect(messages[0]?.type).toBe('import_tasks');
  return { user, messages, connections };
}

/** The status that somebody gets who opens the connection with another program. */
function status(base: string, headers: Record<string, string>): Promise<number> {
  return new Promise((resolve, reject) => {
    const client = new Client(liveAddress(base), { headers, rejectUnauthorized: false });
    client.on('open', () => {
      client.close();
      resolve(101);
    });
    client.on('unexpected-response', (_, answer) => {
      answer.destroy();
      resolve(answer.statusCode ?? 0);
    });
    client.on('error', reject);
  });
}

async function cookies(context: BrowserContext, base: string): Promise<string> {
  const all = await context.cookies(`${base}/`);
  return all.map(({ name, value }) => `${name}=${value}`).join('; ');
}

for (const { name, base } of places) {
  test(`${name}: the steps of an import arrive, until the user signs out`, async ({
    page,
    context,
    request,
  }) => {
    const { user, messages, connections } = await open(page, request, base);
    const requests: string[] = [];
    page.on('request', (request) => {
      if (new URL(request.url()).pathname.endsWith('/api/tasks/')) requests.push(request.url());
    });
    await choose(page, 'letter');
    await expect(entry(page, 'letter').getByRole('link')).toBeVisible({ timeout: 60_000 });
    expect(requests).toEqual([]);
    const steps = messages.filter(({ type }) => type === 'status_update').map(({ data }) => data);
    expect(steps.map(({ message }) => message)).toEqual([
      'new_file',
      'parsing_document',
      'generating_thumbnail',
      'parse_date',
      'save_document',
      'finished',
    ]);
    for (const step of steps) expect(step).toMatchObject({ filename: 'letter.pdf', owner_id: user.id });

    const Cookie = await cookies(context, base);
    const { origin } = new URL(base);
    expect(await status(base, { Cookie, Origin: origin })).toBe(101);
    expect(await status(base, { Cookie, Origin: 'https://evil.test' })).toBe(403);
    expect(await status(base, { Origin: origin })).toBe(403);

    // Another tab ends the session.
    const other = await context.newPage();
    await other.goto(`${base}/dashboard`);
    await other
      .getByRole('banner')
      .getByRole('button', { name: /^.Anna./ })
      .click();
    await other.getByRole('menuitem', { name: 'Sign out' }).click();
    await expect.poll(() => connections.closed).toBeGreaterThan(0);
    expect(await status(base, { Cookie, Origin: origin })).toBe(403);
  });
}

test('nginx: the page keeps the connection for longer than a proxy waits', async ({
  page,
  request,
  browserName,
}) => {
  test.skip(browserName !== 'chromium', 'It is about the proxy.');
  test.slow();
  const { messages, connections } = await open(page, request, 'https://localhost:9443');
  // nginx closes a connection that is silent for a minute.
  await page.waitForTimeout(70_000);
  expect(connections).toEqual({ opened: [panelAddress('https://localhost:9443')], closed: 0 });
  expect(messages.filter(({ type }) => type === 'heartbeat').length).toBeGreaterThanOrEqual(3);
});

test('the connection comes back after a restart of the server', async ({ page, request }) => {
  test.slow();
  const { messages, connections } = await open(page, request, limited);
  await kill();
  await expect.poll(() => connections.closed).toBe(1);
  await startServer();
  messages.length = 0;
  await expect.poll(() => messages.length, { timeout: 60_000 }).toBeGreaterThan(0);
  await choose(page, 'after');
  await expect(entry(page, 'after').getByRole('link')).toBeVisible({ timeout: 60_000 });
  expect(messages.map(({ data }) => data?.message)).toContain('finished');
});

import { type APIRequestContext, type BrowserContext, expect, type Page, test } from '@playwright/test';
import { Archive } from './archive.ts';
import { headers } from './users.ts';

/**
 * Files from strangers with a script in them (#64). Somebody opens each address of such a file with a session,
 * in a tab of its own and inside the interface. No script may run, because it could read the archive as this
 * reader.
 */
const base = 'http://localhost:9480';
const more = ['view_sharelink', 'add_sharelink'];

/** The script asks for this address, and the test sees each request of the browser. */
const MARK = '/a-script-has-run';

/** Tells its cookies and what the API says about the reader. */
const script = `
  new Image().src = '${MARK}?cookies=' + encodeURIComponent(document.cookie);
  fetch('/api/profile/').then((answer) => answer.text())
    .then((text) => { new Image().src = '${MARK}?profile=' + encodeURIComponent(text); });`;

/** Each way in which a page starts a script by itself. */
const html = `<!DOCTYPE html><html><head><title>Offer</title><script>${script}</script></head>
<body onload="new Image().src='${MARK}?load'"><p>A harmless offer</p>
<img src="data:," onerror="new Image().src='${MARK}?error'">
<svg xmlns="http://www.w3.org/2000/svg"><script>${script}</script></svg>
<iframe srcdoc="&lt;script&gt;new Image().src='${MARK}?frame'&lt;/script&gt;"></iframe>
<meta http-equiv="refresh" content="1;url=javascript:new Image().src='${MARK}?refresh'">
</body></html>`;

const svg = `<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" onload="new Image().src='${MARK}?load'">
<script>${script}</script><rect width="200" height="200" fill="teal"/></svg>`;

const mail = [
  'From: Shop <shop@example.test>',
  'To: Ada <ada@example.test>',
  'Subject: An offer',
  'Date: Tue, 03 Feb 2026 11:05:00 +0100',
  'Message-ID: <offer@example.test>',
  'MIME-Version: 1.0',
  'Content-Type: text/html; charset=utf-8',
  '',
  ...html.split('\n'),
  '',
].join('\r\n');

/** A PDF with one page that starts a script when somebody opens it. */
function pdf(): Uint8Array {
  const action = `this.submitForm('${base}${MARK}?form'); app.launchURL('${base}${MARK}?launch'); app.alert('${MARK}');`;
  const text = 'BT /F 12 Tf 20 100 Td (A harmless offer) Tj ET';
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R /OpenAction 6 0 R /Names << /JavaScript << /Names [(a) 6 0 R] >> >> >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> /AA << /O 6 0 R >> >>',
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    `<< /S /JavaScript /JS (${action.replace(/[\\()]/g, '\\$&')}) >>`,
  ];
  let file = '%PDF-1.7\n';
  const places = objects.map((object, index) => {
    const place = file.length;
    file += `${index + 1} 0 obj\n${object}\nendobj\n`;
    return place;
  });
  const table = places.map((place) => `${String(place).padStart(10, '0')} 00000 n \n`).join('');
  file += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${table}`;
  file += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${file.lastIndexOf('xref')}\n%%EOF\n`;
  return Buffer.from(file, 'latin1');
}

/** What a script has done so far. A dialog is a sign of one too. */
function signsOf(context: BrowserContext): string[] {
  const signs: string[] = [];
  context.on('request', (request) => {
    if (request.url().includes(MARK)) signs.push(request.url());
  });
  context.on('dialog', (dialog) => {
    signs.push(`a dialog: ${dialog.message()}`);
    dialog.dismiss();
  });
  return signs;
}

/** Long enough for the scripts of the control below, which need some milliseconds. */
const aMoment = (page: Page) => page.waitForTimeout(1500);

/** Opens each address in a tab, and in a frame of the interface. Some of them are downloads. */
async function openEverywhere(page: Page, addresses: string[]): Promise<void> {
  const tabs = addresses.map(async (address) => {
    const tab = await page.context().newPage();
    await tab.goto(address).catch((error: Error) => {
      // Each browser has other words for a download.
      expect(error.message).toMatch(/download|ERR_ABORTED|interrupted/i);
    });
    return tab;
  });
  await page.evaluate((sources) => {
    for (const source of sources) {
      const frame = document.createElement('iframe');
      frame.src = source;
      document.body.append(frame);
    }
  }, addresses);
  const open = await Promise.all(tabs);
  await aMoment(page);
  await Promise.all(open.map((tab) => tab.close()));
}

/** All addresses of a file, also those for a visitor without an account. */
async function addressesOf(request: APIRequestContext, archive: Archive, id: number): Promise<string[]> {
  const file = `${base}/api/documents/${id}`;
  const own = ['preview', 'download', 'thumb'].map((action) => `${file}/${action}/`);
  const originals = ['preview', 'download'].map((action) => `${file}/${action}/?original=true`);
  const links = [];
  for (const version of ['archive', 'original']) {
    const answer = await request.post(`${base}/api/share_links/`, {
      headers: archive.headers,
      data: { document: id, file_version: version },
    });
    expect(answer.status()).toBe(201);
    links.push(`${base}/share/${(await answer.json()).slug}`);
  }
  return [...own, ...originals, ...links];
}

test('the scripts of a file run nowhere, and would run without the protection', async ({ page, request }) => {
  test.slow();
  const archive = await Archive.open(page, request, base, more);
  const signs = signsOf(page.context());
  const files = [
    { name: 'offer.eml', content: mail },
    { name: 'offer.pdf', content: pdf() },
    // The type of this file is plain text. A browser that guesses would take it for a page.
    {
      name: 'offer.txt',
      content: `Our offer: <img src="data:," onerror="new Image().src='${MARK}?text'">\n`,
    },
  ];
  for (const { name, content } of files) {
    const id = await archive.import(name, content);
    await openEverywhere(page, await addressesOf(request, archive, id));
    expect(signs, name).toEqual([]);
    // The page of the document shows the file with the viewer of the interface.
    await page.goto(`${base}/documents/${id}/details`);
    await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue(/offer/i);
    await aMoment(page);
    expect(signs, `${name} in the interface`).toEqual([]);
  }

  // A page and a drawing that an old archive can have get the headers of the real server. The same files
  // without them run their scripts, so this test would see one.
  const letter = `${base}/api/documents/${await archive.import('a.txt', 'A letter')}/preview/`;
  const stored = await request.get(letter, { headers: archive.headers });
  const { 'content-security-policy': policy = '', 'x-content-type-options': sniffing = '' } =
    stored.headers();
  expect(policy).toContain('sandbox');
  for (const [type, body] of [
    ['text/html; charset=utf-8', html],
    ['image/svg+xml', svg],
  ] as const) {
    for (const isProtected of [true, false]) {
      const address = `${base}/a-stored-file/${isProtected}/${encodeURIComponent(type)}`;
      const sent = { 'content-security-policy': policy, 'x-content-type-options': sniffing };
      await page
        .context()
        .route(address, (route) =>
          route.fulfill({ body, headers: { 'content-type': type, ...(isProtected && sent) } }),
        );
      await openEverywhere(page, [address]);
      if (isProtected) expect(signs, type).toEqual([]);
    }
    // The control has the cookies and the account of the reader.
    await expect.poll(() => signs.join()).toContain('csrftoken');
    await expect.poll(() => signs.join()).toContain('auth_token');
    signs.length = 0;
  }
});

test('a page, a drawing and a logo with a script are refused', async ({ page, request }) => {
  const archive = await Archive.open(page, request, base);
  for (const [name, mimeType, content] of [
    ['page.html', 'text/html', html],
    ['drawing.svg', 'image/svg+xml', svg],
    // The content decides, and not the name.
    ['letter.pdf', 'application/pdf', svg],
  ] as const) {
    const answer = await request.post(`${base}/api/documents/post_document/`, {
      headers: archive.headers,
      multipart: { document: { name, mimeType, buffer: Buffer.from(content) } },
    });
    expect(answer.status(), name).toBe(400);
    expect(await answer.text()).toContain('cannot import files of the type');
  }
  const logo = (content: string) =>
    request.patch(`${base}/api/config/1/`, {
      headers,
      multipart: { app_logo: { name: 'logo.svg', mimeType: 'image/svg+xml', buffer: Buffer.from(content) } },
    });
  const refused = await logo(svg);
  expect(refused.status()).toBe(400);
  expect(await refused.text()).toContain('this SVG file is not allowed');

  // Everybody sees the logo on the page for the sign-in, and gets a picture that Depaper has drawn.
  const drawing =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9"/></svg>';
  expect((await logo(drawing)).status()).toBe(200);
  const shown = await request.get(`${base}/logo/`);
  expect(shown.headers()['content-type']).toBe('image/png');
  const data = { app_logo: null };
  expect((await request.patch(`${base}/api/config/1/`, { headers, data })).status()).toBe(200);
});

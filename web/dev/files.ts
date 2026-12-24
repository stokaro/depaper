/**
 * The files of the synthetic documents: previews, thumbnails and downloads, with the headers and the partial
 * answers of the real server.
 */

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';
import type { components } from '../src/api/schema.ts';
import { completeDocument } from './archive.ts';
import { createPdf } from './pdf.ts';

type Document = components['schemas']['Document'];

/** A picture with four fields: red, green, blue and white, in the direction of reading. */
export function createPng(width: number, height: number): Buffer {
  const colors = [
    [208, 32, 32],
    [32, 160, 64],
    [32, 64, 192],
    [255, 255, 255],
  ];
  const rows = Array.from({ length: height }, (_, y) =>
    Buffer.from([
      0,
      ...Array.from(
        { length: width },
        (_, x) => colors[Number(x * 2 >= width) + 2 * Number(y * 2 >= height)] ?? [],
      ).flat(),
    ]),
  );
  const chunk = (name: string, content: Buffer) => {
    const named = Buffer.concat([Buffer.from(name), content]);
    const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    length.writeUInt32BE(content.length);
    sum.writeUInt32BE(crc32(named));
    return Buffer.concat([length, named, sum]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2], 8);
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    signature,
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(rows))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** Everything that a stranger would try. A test looks whether one of these addresses is asked for. */
const foreign = 'https://foreign.test';
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" onload="fetch('${foreign}/onload')">
  <script>document.documentElement.setAttribute('data-ran', ''); fetch('${foreign}/script')</script>
  <image href="${foreign}/picture.png" width="300" height="200" />
  <rect x="10" y="10" width="280" height="180" fill="#20a040" />
</svg>`;
const html = `<!doctype html><title>Letter</title><script>parent.document.title = 'taken over'</script>
<img src="${foreign}/pixel.png" onerror="fetch('${foreign}/onerror')"><p>Dear customer</p>`;
const hostilePdf = {
  catalog:
    `/OpenAction << /S /JavaScript /JS (app.launchURL\\("${foreign}/open"\\); this.submitForm\\("${foreign}/submit"\\);) >>` +
    ` /AcroForm << /Fields [] /NeedAppearances true >>`,
  annotations: [
    `<< /Type /Annot /Subtype /Link /Rect [64 600 300 640] /A << /S /URI /URI (${foreign}/link) >> >>`,
    '<< /Type /Annot /Subtype /Link /Rect [64 540 300 580] /A << /S /Launch /F (calc.exe) >> >>',
    '<< /Type /Annot /Subtype /Link /Rect [64 480 300 520] /A << /S /URI /URI (javascript:alert\\(1\\)) >> >>',
    '<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (send) /Rect [64 420 300 460] ' +
      `/MK << /CA (Send) >> /A << /S /SubmitForm /F (${foreign}/form) /Flags 4 >> /AA << /U << /S /JavaScript /JS (app.alert\\(1\\)) >> >> >>`,
  ],
};
const line = 'Paid on Monday. <b>Not bold</b> <script>alert(1)</script> Grüße, 你好\n';

interface Sample {
  type: string;
  content: () => string | Uint8Array;
  /** How many bytes arrive in a second. Without it, everything arrives at once. */
  speed?: number;
  /** The connection breaks after so many bytes. A request for a part with an end is not affected. */
  breaksAfter?: number;
  pages?: number;
  hasThumbnail?: boolean;
}

/** One document for each kind of file. They have an address but are not in the list. */
const files = {
  text: { type: 'text/plain', content: () => line.repeat(40) },
  longText: { type: 'text/plain', content: () => `${line.repeat(60_000)}The last line` },
  table: { type: 'text/csv', content: () => 'day,amount\n2026-03-02,"12,50"\n' },
  picture: { type: 'image/png', content: () => createPng(1600, 1200) },
  svg: { type: 'image/svg+xml', content: () => svg },
  tiff: { type: 'image/tiff', content: () => readFileSync(join(import.meta.dirname, 'tiff/pages.tif')) },
  unknownPicture: { type: 'image/heic', content: () => 'no browser reads this' },
  html: { type: 'text/html', content: () => html },
  mail: { type: 'message/rfc822', content: () => `Subject: Hello\nContent-Type: text/html\n\n${html}` },
  hostilePdf: { type: 'application/pdf', content: () => createPdf('Hostile', 'A stranger', 1, hostilePdf) },
  damagedPdf: { type: 'application/pdf', content: () => 'not a PDF', hasThumbnail: false },
  slowPdf: {
    type: 'application/pdf',
    content: () => createPdf('Slow', 'A weak connection', 300),
    speed: 100_000,
    pages: 300,
  },
  brokenPdf: {
    type: 'application/pdf',
    content: () => createPdf('Broken', 'A lost connection', 300),
    breaksAfter: 100_000,
    pages: 300,
  },
} satisfies Record<string, Sample>;

type SampleName = keyof typeof files;
const names = Object.keys(files) as SampleName[];
const firstSample = 900_001;

/** The address of a document with this kind of file. */
export const sample = (name: SampleName): number => firstSample + names.indexOf(name);

const sampleOf = (id: number): [SampleName, Sample] | undefined => {
  const name = names[id - firstSample];
  return name && [name, files[name]];
};

export function sampleDocument(id: number): Document | undefined {
  const [name, file] = sampleOf(id) ?? [];
  if (!name || !file) return undefined;
  return completeDocument({
    id,
    title: `A document with the file ${name}`,
    created: '2026-10-12',
    mime_type: file.type,
    page_count: file.pages ?? 1,
  });
}

/** A page as gray lines, with its title and its sender. */
function thumbnail(title: string, sender: string): string {
  const plain = (text: string) => text.replace(/[<&]/g, '');
  const lines = Array.from({ length: 14 }, (_, index) => {
    const length = 300 - ((index * 37 + title.length * 13) % 120);
    return `<path d="M48 ${190 + index * 20}h${length}" stroke="#9aa3a9" stroke-width="5" />`;
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="424" height="600" viewBox="0 0 424 600" font-family="sans-serif">
  <rect width="424" height="600" fill="#fff" />
  <text x="48" y="62" font-size="13" font-weight="bold">${plain(sender)}</text>
  <path d="M48 74h328" stroke="#333" />
  <text x="48" y="130" font-size="22" font-weight="bold">${plain(title)}</text>
  ${lines.join('')}
</svg>`;
}

const sandbox = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox";

/** A part of the content after the other, as over a weak connection. */
function inSteps(content: Uint8Array, speed: number, breaksAfter: number): ReadableStream<Uint8Array> {
  const step = 16_384;
  let at = 0;
  return new ReadableStream({
    async pull(controller) {
      await new Promise((resolve) => setTimeout(resolve, (step / speed) * 1000));
      if (at >= breaksAfter) return controller.error(new Error('The connection breaks'));
      controller.enqueue(content.subarray(at, at + step));
      at += step;
      if (at >= content.length) controller.close();
    },
  });
}

/** The answer to `/api/documents/<id>/<action>/`, or undefined if the action has no file. */
export function fileAnswer(
  document: Document,
  sender: string,
  action: string | undefined,
  request: Request,
): Response | undefined {
  if (!['preview', 'download', 'thumb'].includes(action ?? '')) return undefined;
  const [, file] = sampleOf(document.id) ?? [];
  const title = document.title || `Document ${document.id}`;
  if (action === 'thumb' && file?.hasThumbnail === false) {
    return Response.json({ detail: 'The file is missing.' }, { status: 404 });
  }
  const { type, content, speed, breaksAfter }: Sample =
    action === 'thumb'
      ? { type: 'image/svg+xml', content: () => thumbnail(title, sender) }
      : (file ?? {
          type: 'application/pdf',
          content: () => createPdf(title, sender, document.page_count ?? 1),
        });
  const whole = Buffer.from(content());
  // A browser would save a table and not show it.
  const shown = type === 'text/csv' && action === 'preview' ? 'text/plain' : type;
  const mark = `${crc32(whole).toString(16)}-${whole.length}`;
  const headers: Record<string, string> = {
    'Content-Type': shown.startsWith('text/') ? `${shown}; charset=utf-8` : shown,
    'Content-Disposition': action === 'download' ? 'attachment; filename="file"' : 'inline; filename="file"',
    'X-Content-Type-Options': 'nosniff',
    'Accept-Ranges': 'bytes',
    // A new title is another file for the disk of the reader, and the same one for a page that loads it.
    'Depaper-File-Mark': mark,
    ...(action !== 'download' && { ETag: `"${mark}-${crc32(document.title).toString(16)}"` }),
    ...(type !== 'application/pdf' && { 'Content-Security-Policy': sandbox }),
    ...(action !== 'download' && { 'Cache-Control': 'no-cache' }),
  };
  const [, first, last] = /^bytes=(\d+)-(\d*)$/.exec(request.headers.get('Range') ?? '') ?? [];
  const start = Number(first ?? 0);
  const end = Math.min(last ? Number(last) + 1 : whole.length, whole.length);
  const part = whole.subarray(start, end);
  headers['Content-Length'] = String(part.length);
  if (first !== undefined) headers['Content-Range'] = `bytes ${start}-${end - 1}/${whole.length}`;
  const isLost = breaksAfter !== undefined && !last;
  const body =
    speed || isLost ? inSteps(part, speed ?? Infinity, isLost ? breaksAfter : Infinity) : (part as BodyInit);
  return new Response(body, { status: first === undefined ? 200 : 206, headers });
}

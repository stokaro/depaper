/**
 * Serves the built interface the way the Depaper server has to serve it: below
 * a path prefix, with a strict content policy, and with index.html for every
 * address of the interface.
 *
 *     node dev/server.ts --folder dist --port 4173 --prefix /paperless/
 */

import { randomBytes } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import type { ReadableStream } from 'node:stream/web';
import { parseArgs } from 'node:util';
import { createApi, sentHeaders } from './api.ts';
import { addLiveConnection } from './live.ts';

const { values } = parseArgs({
  options: {
    folder: { type: 'string', default: 'dist' },
    port: { type: 'string', default: '4173' },
    prefix: { type: 'string', default: '/' },
  },
});
const folder = join(import.meta.dirname, '..', values.folder);

/**
 * Nothing from another place and no inline script. React Aria adds one small
 * style element and gives it the nonce. PDF.js decodes images with WebAssembly.
 * The viewer of the browser stands in a frame.
 */
const contentPolicy = (nonce: string) =>
  [
    "default-src 'none'",
    "script-src 'self' 'wasm-unsafe-eval'",
    "worker-src 'self'",
    `style-src 'self' 'nonce-${nonce}'`,
    "img-src 'self' blob: data:",
    "font-src 'self' data:",
    "connect-src 'self'",
    "manifest-src 'self'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-src 'self'",
    "frame-ancestors 'self'",
  ].join('; ');

const types: Record<string, string> = {
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.mjs': 'text/javascript; charset=utf-8',
  '.md': 'text/plain; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.wasm': 'application/wasm',
  '.woff2': 'font/woff2',
};

const api = createApi();
const page = (await readFile(join(folder, 'index.html'), 'utf8')).replace(
  '<base href="/">',
  `<base href="${values.prefix}">`,
);

async function answer(request: Request, path: string): Promise<Response> {
  if (path.startsWith('/api/')) {
    const url = new URL(request.url);
    url.pathname = path;
    return api.answer(new Request(url, request));
  }
  if (path === '/healthz') return new Response('ok');
  // The real one has the title of the installation, see crates/http/src/home_screen.rs.
  if (path === '/manifest.webmanifest')
    return Response.json({ name: 'Depaper' }, { headers: { 'Content-Type': 'application/manifest+json' } });
  // The real server writes these pages itself. Here, a link stands for the form.
  if (path.startsWith('/accounts/')) {
    const next = new URL(request.url).searchParams.get('next') ?? '';
    const link = next.startsWith('/') && !/["<]/.test(next) ? `<a href="${next}">Sign in</a>` : '';
    return new Response(`<!doctype html><title>Page of the server</title>${link}`, {
      headers: { 'Content-Type': 'text/html; charset=utf-8' },
    });
  }
  const extension = extname(path);
  // A missing file must not look like a page, or nobody notices that it is missing.
  if (extension || path.startsWith('/assets/')) {
    try {
      const body = await readFile(join(folder, normalize(path)));
      return new Response(body, {
        headers: { 'Content-Type': types[extension] ?? 'application/octet-stream' },
      });
    } catch {
      return new Response('Not found', { status: 404 });
    }
  }
  const nonce = randomBytes(16).toString('base64');
  const headers = {
    'Content-Type': 'text/html; charset=utf-8',
    'Content-Security-Policy': contentPolicy(nonce),
  };
  return new Response(page.replace('content="">', `content="${nonce}">`), { headers });
}

const server = createServer(async (incoming, outgoing) => {
  const url = new URL(incoming.url ?? '/', `http://${incoming.headers.host}`);
  if (!url.pathname.startsWith(values.prefix)) {
    outgoing.writeHead(404).end('Outside of the path prefix');
    return;
  }
  const chunks: Buffer[] = [];
  try {
    for await (const chunk of incoming) chunks.push(chunk);
  } catch {
    // The connection has ended in the middle of the request, so nobody waits for an answer.
    return;
  }
  const request = new Request(url, {
    method: incoming.method ?? 'GET',
    headers: sentHeaders(incoming.headers),
    ...(chunks.length ? { body: Buffer.concat(chunks) } : {}),
  });
  const response = await answer(request, `/${url.pathname.slice(values.prefix.length)}`);
  outgoing.writeHead(response.status, Object.fromEntries(response.headers));
  if (!response.body) return outgoing.end();
  // A browser that leaves does not wait for the rest.
  await pipeline(Readable.fromWeb(response.body as ReadableStream), outgoing).catch(() => {});
});
addLiveConnection(server, `${values.prefix}ws/status/`, api.listen);
server.listen(Number(values.port), '127.0.0.1', () => {
  console.log(`http://127.0.0.1:${values.port}${values.prefix}`);
});

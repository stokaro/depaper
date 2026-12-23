import { createReadStream, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join } from 'node:path';
import { gzipSync } from 'node:zlib';
import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { createApi } from './dev/api.ts';
import { createTestLanguages } from './dev/test-languages.ts';

const packages = join(import.meta.dirname, 'node_modules');

/** The version is in the path, because browsers keep the files below assets/ for a year. */
const pdfVersion = JSON.parse(readFileSync(join(packages, 'pdfjs-dist/package.json'), 'utf8')).version;

/** Character maps, fonts, decoders and signs of notes that PDF.js loads by name while it shows a file. */
function pdfFiles(): Plugin {
  const source = join(packages, 'pdfjs-dist');
  const folders: Record<string, string> = {
    cmaps: 'cmaps',
    standard_fonts: 'standard_fonts',
    wasm: 'wasm',
    iccs: 'iccs',
    images: 'legacy/web/images',
  };
  // QuickJS would run scripts of a PDF. Depaper never does that, so it does not ship.
  // The other pictures belong to the toolbar of PDF.js, which Depaper does not use.
  const ships = (folder: string, file: string) =>
    folder === 'images' ? file.startsWith('annotation-') : !file.toLowerCase().includes('quickjs');
  const filesOf = (folder: string) =>
    readdirSync(join(source, folders[folder] ?? '')).filter((file) => ships(folder, file));
  return {
    name: 'depaper-pdf-files',
    generateBundle() {
      for (const [folder, path] of Object.entries(folders)) {
        for (const file of filesOf(folder)) {
          this.emitFile({
            type: 'asset',
            fileName: `assets/pdf/${pdfVersion}/${folder}/${file}`,
            source: readFileSync(join(source, path, file)),
          });
        }
      }
    },
    configureServer(server) {
      server.middlewares.use(`/assets/pdf/${pdfVersion}/`, (request, response, next) => {
        const [folder = '', file = ''] = (request.url ?? '').slice(1).split('/');
        const path = folders[folder];
        if (!path || !filesOf(folder).includes(file)) return next();
        const type = { '.wasm': 'application/wasm', '.svg': 'image/svg+xml' }[extname(file)];
        if (type) response.setHeader('Content-Type', type);
        createReadStream(join(source, path, file)).pipe(response);
      });
    },
  };
}

/**
 * License texts of the parts that the list of packages does not name: the font,
 * and core-js inside PDF.js. The data files of PDF.js bring their own.
 */
function assetLicenses(): Plugin {
  return {
    name: 'depaper-asset-licenses',
    generateBundle() {
      this.emitFile({
        type: 'asset',
        fileName: 'licenses/commissioner-font.txt',
        source: readFileSync(join(packages, '@fontsource-variable/commissioner/LICENSE')),
      });
      this.emitFile({
        type: 'asset',
        fileName: 'licenses/core-js.txt',
        source: readFileSync(join(import.meta.dirname, 'licenses/core-js.txt')),
      });
    },
  };
}

/**
 * Puts a copy in the format gzip next to each file that gets at least 1 KB
 * smaller, for the server to send. index.html has none, because the server
 * changes it.
 */
function compressedFiles(): Plugin {
  return {
    name: 'depaper-compressed-files',
    writeBundle({ dir = '' }, bundle) {
      for (const name of Object.keys(bundle)) {
        const path = join(dir, name);
        const content = readFileSync(path);
        const small = gzipSync(content, { level: 9 });
        const saved = content.length - small.length;
        if (name !== 'index.html' && saved >= 1024) writeFileSync(`${path}.gz`, small);
      }
    },
  };
}

/** The test languages exist while developing and in the build for the browser tests, never in a release. */
function testLanguages(enabled: boolean): Plugin {
  const name = 'virtual:test-languages';
  return {
    name: 'depaper-test-languages',
    resolveId: (id) => (id === name ? `\0${name}` : null),
    load(id) {
      if (id !== `\0${name}`) return null;
      const english = readFileSync(join(import.meta.dirname, 'locales/en.ftl'), 'utf8');
      return `export default ${JSON.stringify(enabled ? createTestLanguages(english) : {})}`;
    },
  };
}

/** Answers API requests from the synthetic archive during `pnpm dev`. */
function syntheticApi(): Plugin {
  return {
    name: 'depaper-synthetic-api',
    configureServer(server) {
      const api = createApi();
      server.middlewares.use(async (incoming, outgoing, next) => {
        if (!incoming.url?.startsWith('/api/')) return next();
        const chunks: Buffer[] = [];
        for await (const chunk of incoming) chunks.push(chunk);
        const response = await api(
          new Request(new URL(incoming.url, 'http://127.0.0.1'), {
            method: incoming.method ?? 'GET',
            ...(chunks.length ? { body: Buffer.concat(chunks) } : {}),
          }),
        );
        outgoing.writeHead(response.status, Object.fromEntries(response.headers));
        outgoing.end(Buffer.from(await response.arrayBuffer()));
      });
    },
  };
}

export default defineConfig(({ mode }) => ({
  // All addresses are relative to <base href>, which the server sets to its path prefix.
  base: './',
  plugins: [
    react(),
    pdfFiles(),
    assetLicenses(),
    compressedFiles(),
    testLanguages(mode !== 'production'),
    syntheticApi(),
  ],
  server: { host: '127.0.0.1' },
  build: {
    outDir: mode === 'test' ? 'dist-test' : 'dist',
    // The step that shrinks CSS needs lightningcss, see pnpm-workspace.yaml.
    cssMinify: false,
    license: { fileName: 'licenses/packages.md' },
  },
  test: { include: ['src/**/*.test.ts', 'dev/**/*.test.ts', 'scripts/**/*.test.ts'] },
}));

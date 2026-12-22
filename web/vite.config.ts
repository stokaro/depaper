import { createReadStream, readdirSync, readFileSync } from 'node:fs';
import { extname, join } from 'node:path';
import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { createApi } from './dev/api.ts';
import { createTestLanguages } from './dev/test-languages.ts';

const packages = join(import.meta.dirname, 'node_modules');

/** Character maps, fonts and decoders that PDF.js loads by name while it reads a file. */
function pdfFiles(): Plugin {
  const source = join(packages, 'pdfjs-dist');
  const folders = ['cmaps', 'standard_fonts', 'wasm', 'iccs'];
  // QuickJS would run scripts of a PDF. Depaper never does that, so it does not ship.
  const filesOf = (folder: string) =>
    folders.includes(folder)
      ? readdirSync(join(source, folder)).filter((file) => !file.toLowerCase().includes('quickjs'))
      : [];
  return {
    name: 'depaper-pdf-files',
    generateBundle() {
      for (const folder of folders) {
        for (const file of filesOf(folder)) {
          this.emitFile({
            type: 'asset',
            fileName: `assets/pdf/${folder}/${file}`,
            source: readFileSync(join(source, folder, file)),
          });
        }
      }
    },
    configureServer(server) {
      server.middlewares.use('/assets/pdf/', (request, response, next) => {
        const [folder = '', file = ''] = (request.url ?? '').slice(1).split('/');
        if (!filesOf(folder).includes(file)) return next();
        if (extname(file) === '.wasm') response.setHeader('Content-Type', 'application/wasm');
        createReadStream(join(source, folder, file)).pipe(response);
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
  plugins: [react(), pdfFiles(), assetLicenses(), testLanguages(mode !== 'production'), syntheticApi()],
  server: { host: '127.0.0.1' },
  build: {
    outDir: mode === 'test' ? 'dist-test' : 'dist',
    // The step that shrinks CSS needs lightningcss, see pnpm-workspace.yaml.
    cssMinify: false,
    license: { fileName: 'licenses/packages.md' },
  },
  test: { include: ['src/**/*.test.ts', 'dev/**/*.test.ts', 'scripts/**/*.test.ts'] },
}));

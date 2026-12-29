import { createReadStream, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join, relative, sep } from 'node:path';
import { gzipSync } from 'node:zlib';
import react from '@vitejs/plugin-react';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { createApi, sentHeaders } from './dev/api.ts';
import { addLiveConnection } from './dev/live.ts';
import { createTestLanguages } from './dev/test-languages.ts';
import { folders, languagesIn, readCatalogs, readSource, translatedPercent } from './scripts/catalog.ts';
import { findCopyleft } from './scripts/check-licenses.ts';
import { type CutTexts, cutTexts, findParts, partOf, waitForTexts } from './scripts/text-parts.ts';

const packages = join(import.meta.dirname, 'node_modules');
const sourceFolder = join(import.meta.dirname, 'src');
/** The place of a file below src/. For a package, it begins with two dots. */
const placeOf = (id: string) => relative(sourceFolder, id.split('?')[0] ?? '').replaceAll(sep, '/');
const textFolder = 'assets/texts/';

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
  // PDF.js has old versions of these fonts, which are under the GPL. The new
  // ones have the same names and widths, and are under the Open Font License.
  const placeOf = (folder: string, file: string) =>
    /^(LiberationSans-|LICENSE_LIBERATION)/.test(file)
      ? join(import.meta.dirname, 'fonts/liberation', file.replace('LICENSE_LIBERATION', 'LICENSE'))
      : join(source, folders[folder] ?? '', file);
  return {
    name: 'depaper-pdf-files',
    generateBundle() {
      for (const folder of Object.keys(folders)) {
        for (const file of filesOf(folder)) {
          this.emitFile({
            type: 'asset',
            fileName: `assets/pdf/${pdfVersion}/${folder}/${file}`,
            source: readFileSync(placeOf(folder, file)),
          });
        }
      }
    },
    configureServer(server) {
      server.middlewares.use(`/assets/pdf/${pdfVersion}/`, (request, response, next) => {
        const [folder = '', file = ''] = (request.url ?? '').slice(1).split('/');
        if (!(folder in folders) || !filesOf(folder).includes(file)) return next();
        const type = { '.wasm': 'application/wasm', '.svg': 'image/svg+xml' }[extname(file)];
        if (type) response.setHeader('Content-Type', type);
        createReadStream(placeOf(folder, file)).pipe(response);
      });
    },
  };
}

/**
 * License texts of the parts that the list of packages does not name: the
 * fonts, and core-js inside PDF.js. The data files of PDF.js bring their own.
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
      this.emitFile({
        type: 'asset',
        fileName: 'licenses/liberation-fonts.txt',
        source: readFileSync(join(import.meta.dirname, 'fonts/liberation/LICENSE')),
      });
    },
  };
}

/**
 * Stops the build when a file for the browser is under a GNU license. The check
 * of the packages does not see that: PDF.js is under the Apache License, and
 * some of its data files are not.
 */
function permissiveFiles(): Plugin {
  return {
    name: 'depaper-permissive-files',
    generateBundle(_, bundle) {
      for (const file of Object.values(bundle)) {
        // The texts of licenses name others, for example as a choice.
        if (file.fileName.startsWith('licenses/')) continue;
        const found = findCopyleft(file.type === 'chunk' ? file.code : file.source);
        if (found) this.error(`${file.fileName} contains "${found}"`);
      }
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

/**
 * How much a browser may have to load, in KB after compression. A phone with a
 * weak connection loads 200 KB in a second. So the interface starts there in
 * little more than a second, and each further page takes half a second at most.
 * Only the preview and printing may be larger, because PDF.js alone has 270 KB.
 * The page editor loads this same preview reader (pdf-file) separately when
 * it needs pictures. Removing a password does not need it.
 *
 * React, React Aria and the router are 180 KB of the start. The rest is the
 * frame around the pages, and everything that can appear on each of them. A new
 * page adds only its entry in the navigation and a few lines to it, because its
 * script and its texts load with the page. So the limit is close to the 220 KB
 * that the start has now. The limit of a page is 105 KB and not 100, because it
 * includes its texts, up to 4 KB. They were a part of the start before.
 *
 * A page that comes too close to its limit has to load a part of itself later,
 * for example a dialog. Raise a limit only with a reason in this comment.
 *
 * The build for the browser tests is not measured.
 */
const sizeLimits = { start: 225, page: 105, preview: 320 };

/** Stops the build when the interface becomes too large to load quickly. */
function sizeLimit(): Plugin {
  return {
    name: 'depaper-size-limit',
    generateBundle(_, bundle) {
      const chunks = new Map(
        Object.values(bundle).flatMap((file) => (file.type === 'chunk' ? [[file.fileName, file]] : [])),
      );
      const isScript = (name: string) => /\.(?:js|css|json)$/.test(name);
      const size = (names: Iterable<string>) => {
        const files = [...names].flatMap((name) => bundle[name] ?? []).filter((f) => isScript(f.fileName));
        const bytes = files.map((file) => gzipSync(file.type === 'chunk' ? file.code : file.source).length);
        return Math.round(bytes.reduce((sum, length) => sum + length, 0) / 1000);
      };
      /** A chunk, and everything that the browser has to load before it can run. */
      const needs = (name: string, found = new Set<string>()): Set<string> => {
        const chunk = chunks.get(name);
        if (!chunk || found.has(name)) return found;
        found.add(name);
        for (const style of chunk.viteMetadata?.importedCss ?? []) found.add(style);
        for (const other of chunk.imports) needs(other, found);
        return found;
      };
      const entry = [...chunks.values()].find((chunk) => chunk.isEntry);
      if (!entry) return;
      const start = needs(entry.fileName);
      const report = (name: string, files: Iterable<string>, limit: number) => {
        const total = size(files);
        this.info(`${name} loads ${total} KB, the limit is ${limit} KB`);
        if (total > limit) this.error(`${name} loads ${total} KB, more than the limit of ${limit} KB`);
      };
      report('The start of the interface', start, sizeLimits.start);
      for (const chunk of chunks.values()) {
        if (!chunk.isDynamicEntry) continue;
        // The browser loads the texts in one language, so the largest file counts.
        const ending = `/${partOf(placeOf(chunk.facadeModuleId ?? ''))}.json`;
        const [texts] = Object.values(bundle)
          .flatMap((file) => (file.type === 'asset' && file.fileName.endsWith(ending) ? [file] : []))
          .sort((one, other) => other.source.length - one.source.length);
        const scripts = [...needs(chunk.fileName)].filter((name) => !start.has(name));
        const more = [...scripts, ...(texts ? [texts.fileName] : [])];
        const hasPdf = ['pdf-viewer', 'print-pages', 'pdf-file'].includes(chunk.name);
        const limit = hasPdf ? sizeLimits.preview : sizeLimits.page;
        report(chunk.name, more, limit);
      }
    },
  };
}

/**
 * The texts of the interface. Translators have one file for each language, and the build cuts it into the texts
 * of the start and those of each part that loads later, see scripts/text-parts.ts. The comments are for
 * translators, and nobody shall see an old translation, so the build leaves both out.
 *
 * While developing, all texts belong to the start. The test languages exist there and in the build for the
 * browser tests, never in a release.
 */
function interfaceTexts(mode: string): Plugin {
  const name = 'virtual:texts';
  let isBuild = false;
  /** A build reads the files once. */
  let texts: CutTexts | undefined;
  const read = () => {
    if (isBuild && texts) return texts;
    const sources = new Map(
      languagesIn(folders.interface).map((language) => [language, readSource(folders.interface, language)]),
    );
    if (mode !== 'production') {
      const test = createTestLanguages(sources.get('en') ?? '');
      for (const [language, source] of Object.entries(test)) sources.set(language, source);
    }
    texts = cutTexts(sources, isBuild ? findParts : undefined);
    return texts;
  };
  return {
    name: 'depaper-texts',
    enforce: 'pre',
    configResolved: ({ command }) => {
      isBuild = command === 'build';
    },
    buildStart: () => {
      texts = undefined;
    },
    resolveId: (id) => (id === name ? `\0${name}` : null),
    load(id) {
      if (id !== `\0${name}`) return null;
      for (const language of languagesIn(folders.interface))
        this.addWatchFile(join(folders.interface, `${language}.ftl`));
      const { english: start, languages, version } = read();
      const catalogs = readCatalogs();
      const english = catalogs.get('en') ?? new Map();
      const states = [...catalogs].map(([language, found]) => [language, translatedPercent(english, found)]);
      const values = {
        english: start,
        catalogs: languages,
        states: Object.fromEntries(states),
        version,
      };
      return Object.entries(values)
        .map(([key, value]) => `export const ${key} = ${JSON.stringify(value)};`)
        .join('\n');
    },
    transform(code, id) {
      const file = placeOf(id);
      if (!isBuild || file.startsWith('..') || !code.includes('import(')) return null;
      const changed = waitForTexts(code, file, read().parts);
      return changed === undefined ? null : { code: changed, map: null };
    },
    generateBundle(_, bundle) {
      // A release does not have the page with all common parts.
      const ships = new Set(
        Object.values(bundle).flatMap((file) =>
          file.type === 'chunk' ? file.moduleIds.map((id) => partOf(placeOf(id))) : [],
        ),
      );
      const { files, version } = read();
      for (const { language, part, source } of files)
        if (part === 'start' || ships.has(part))
          this.emitFile({
            type: 'asset',
            fileName: `${textFolder}${version}/${language}/${part}.json`,
            source,
          });
    },
    configureServer(server) {
      server.middlewares.use(`/${textFolder}`, (request, response, next) => {
        const [, language, part] = /^\/[^/]+\/([^/]+)\/(.+)\.json$/.exec(request.url ?? '') ?? [];
        const found = read().files.find((file) => file.language === language && file.part === part);
        if (!found) return next();
        response.setHeader('Content-Type', 'application/json').end(found.source);
      });
    },
  };
}

/**
 * React Aria brings its own texts, for example for screen readers, in 34 languages, and a page loads all of
 * them. The interface can use only those that it has a catalog for. The others would be 23 KB of the page of
 * a document, and 5 KB of each start.
 */
function libraryTexts(): Plugin {
  const catalogs = readdirSync(join(import.meta.dirname, 'locales'));
  // React Aria has the newer code of Norwegian.
  const used = new Set(catalogs.map((file) => file.slice(0, 2).replace('no', 'nb')));
  return {
    name: 'depaper-library-texts',
    load(id) {
      const language = /\/react-(?:aria|stately)\/dist\/private\/intl\/\w+\/([a-z]{2})-[A-Z]{2}\.mjs$/.exec(
        id,
      )?.[1];
      // React Aria takes English for a language that it does not have.
      return !language || used.has(language) ? null : `export { default } from './en-US.mjs';`;
    },
  };
}

/** Answers API requests from the synthetic archive during `pnpm dev`. */
function syntheticApi(): Plugin {
  return {
    name: 'depaper-synthetic-api',
    configureServer(server) {
      const api = createApi();
      if (server.httpServer) addLiveConnection(server.httpServer, '/ws/status/', api.listen);
      server.middlewares.use(async (incoming, outgoing, next) => {
        if (!incoming.url?.startsWith('/api/')) return next();
        const chunks: Buffer[] = [];
        for await (const chunk of incoming) chunks.push(chunk);
        const response = await api.answer(
          new Request(new URL(incoming.url, 'http://127.0.0.1'), {
            method: incoming.method ?? 'GET',
            headers: sentHeaders(incoming.headers),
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
    interfaceTexts(mode),
    pdfFiles(),
    assetLicenses(),
    permissiveFiles(),
    compressedFiles(),
    mode === 'production' && sizeLimit(),
    libraryTexts(),
    syntheticApi(),
  ],
  server: { host: '127.0.0.1' },
  build: {
    outDir: mode === 'test' ? 'dist-test' : 'dist',
    // The step that shrinks CSS needs lightningcss, see pnpm-workspace.yaml.
    cssMinify: false,
    license: { fileName: 'licenses/packages.md' },
    rolldownOptions: {
      output: {
        // Without it, the start is cut into a file for each set of pages that share something. Each file is
        // compressed alone, so the start grows with every new page.
        codeSplitting: { groups: [{ name: 'start', tags: ['$initial'] }] },
      },
    },
  },
  test: { include: ['src/**/*.test.ts', 'dev/**/*.test.ts', 'scripts/**/*.test.ts'] },
}));

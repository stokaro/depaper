import { describe, expect, it } from 'vitest';
import { shownMessages } from './catalog.ts';
import { parse } from './syntax.ts';
import { cutTexts, findParts, namesIn, textsFor, unclearImportsIn, waitForTexts } from './text-parts.ts';

const names = (...all: string[]) => new Set(all);

/** Reads the files of a small interface in place of the real one. */
function partsOf(files: Record<string, string>, catalog: Set<string>) {
  const parts = findParts(catalog, (file) => files[file] ?? expect.fail(`nobody has ${file}`));
  const later = [...parts.later].map(([part, texts]) => [part, [...texts].sort()]);
  return { start: [...parts.start].sort(), later: Object.fromEntries(later) };
}

const files = {
  'main.tsx': `import { Frame } from './frame/frame.tsx';
    import type { Only } from './only-types.ts';
    import './styles.css';
    import { useState } from 'react';`,
  'frame/frame.tsx': `export { menu } from './menu.ts';
    const load = async () => (await import('../pages/list.tsx')).List;
    const title = text('welcome');`,
  'frame/menu.ts': `export const menu = ['open', 'close'];`,
  'pages/list.tsx': `import { Row } from './row.tsx';
    type Page = typeof import('../only-types.ts')['Only'];
    const later = () => import('./dialog.tsx');
    text('list'); text('open');`,
  'pages/row.tsx': `import { Frame } from '../frame/frame.tsx'; <Row label="row" />`,
  'pages/dialog.tsx': `const back = () => import('./list.tsx'); text('ask'); text('row');`,
};
const catalog = names('welcome', 'open', 'close', 'list', 'row', 'ask');

describe('the parts of the texts', () => {
  it('have the texts of a file and of everything that it imports, without those of the start', () => {
    expect(partsOf(files, catalog)).toEqual({
      start: ['close', 'open', 'welcome'],
      later: { 'pages/list': ['list', 'row'], 'pages/dialog': ['ask', 'row'] },
    });
  });

  it('leave the start as it is when a page gets ten new texts', () => {
    const more = Array.from({ length: 10 }, (_, index) => `new-${index}`);
    const longer = files['pages/list.tsx'] + more.map((name) => `text('${name}');`).join('');
    const parts = partsOf({ ...files, 'pages/list.tsx': longer }, new Set([...catalog, ...more]));
    expect(parts.start).toEqual(['close', 'open', 'welcome']);
    expect(parts.later['pages/list']).toEqual(['list', ...more, 'row']);
  });
});

describe('the names of texts in a file', () => {
  const find = (code: string) => namesIn(parse(code), names('order-up', 'order-down', 'save', 'saved'));

  it('are literals, also in attributes and lists, and never types', () => {
    expect(find(`const all = ['save'] as const; <A name="saved" />`).names).toEqual(['save', 'saved']);
    expect(find(`type Name = 'save'; let name: 'saved';`).names).toEqual([]);
  });

  it('can come from a template', () => {
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    expect(find('text(`order-${way}`)')).toEqual({ names: ['order-up', 'order-down'], unclear: [] });
  });

  it.each([
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    ['text(`${kind}-${way}`)', ['1: `${kind}-${way}`']],
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    ['\nlanguage.text(`title-${way}`)', ['2: `title-${way}`']],
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    ['const place = `${kind}-${way}`', []],
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    ["text(`${title}` as 'save')", ['1: `${title}`']],
    ["text(('sa' + 've') as 'save')", ["1: 'sa' + 've'"]],
    ["text(document.title as 'save')", ['1: document.title']],
    ["text(isNew ? 'other' as 'save' : name)", ["1: 'other'"]],
    ["text(names[kind] as 'save', { count })", []],
    ["text((known ?? name) as 'save')", []],
  ])('are unclear in %s', (code, unclear) => {
    expect(find(code)).toEqual({ names: [], unclear });
  });
});

it('an import without a fixed name is unclear, because nobody knows its texts', () => {
  const find = (code: string) => unclearImportsIn(parse(code));
  expect(find(`const load = () => import('./page.tsx'); type Page = typeof import('./page.tsx');`)).toEqual(
    [],
  );
  // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
  expect(find('\nconst load = () => import(`./${name}.tsx`);')).toEqual(['2: import(`./${name}.tsx`)']);
  expect(find(`const all = import.meta.glob('./*.tsx');`)).toEqual([`1: import.meta.glob('./*.tsx')`]);
});

describe('the file of a part', () => {
  const english = shownMessages('save = Save\nopen = Open\nclose = Close\n', 'en');

  it('has the English text in place of a missing or an old one, and only then', () => {
    const german = shownMessages('save = Speichern\n# OLD: Opens\nopen = Alt\n', 'de');
    expect(textsFor(names('save', 'open'), english, german)).toEqual({
      own: 'save = Speichern\n',
      english: 'open = Open\n',
    });
  });

  it('exists for each language, and the start of the English one is in the script', () => {
    const sources = new Map([
      ['de', 'save = Speichern\nopen = Auf\n'],
      ['en', 'save = Save\nopen = Open\n'],
    ]);
    const parts = {
      start: names('save'),
      later: new Map([
        ['page', names('open')],
        ['icon', names()],
      ]),
    };
    const cut = cutTexts(sources, () => parts);
    expect(cut.english).toBe('save = Save\n');
    expect(cut.files.map(({ language, part, source }) => [language, part, JSON.parse(source)])).toEqual([
      ['de', 'start', { own: 'save = Speichern\n', english: '' }],
      ['de', 'page', { own: 'open = Auf\n', english: '' }],
      ['en', 'page', { own: '', english: 'open = Open\n' }],
    ]);
    const other = cutTexts(new Map([...sources, ['de', 'save = Sichern\n']]), () => parts);
    expect(other.version).not.toBe(cut.version);
  });
});

it('lets the import of a part wait for its texts, and leaves the others', () => {
  const parts = {
    start: names(),
    later: new Map([
      ['pages/list', names('list')],
      ['pages/icon', names()],
    ]),
  };
  const code = `type List = typeof import('./list.tsx');
const list = async () => (await import('./list.tsx')).List;
const both = () => Promise.all([import('./icon.ts'), import('./list.tsx')]);`;
  expect(waitForTexts(code, 'pages/menu.tsx', parts)).toBe(
    `import { withTexts } from '../text/load.ts';type List = typeof import('./list.tsx');
const list = async () => (await withTexts("pages/list", import('./list.tsx'))).List;
const both = () => Promise.all([import('./icon.ts'), withTexts("pages/list", import('./list.tsx'))]);`,
  );
  expect(waitForTexts(`import('./icon.ts')`, 'pages/menu.tsx', parts)).toBeUndefined();
});

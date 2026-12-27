import { describe, expect, it } from 'vitest';
import { readCatalog, shownMessages, translatedPercent, write } from './catalog.ts';
import { compareCatalogs, textsInCode } from './check-texts.ts';
import { confirmText, markOld, missingTexts } from './texts.ts';

const source = '# A button.\nremove = Remove { $name }\nsave = Save\n';
const english = readCatalog(source, 'en');

describe('the check of the texts', () => {
  it('finds a placeholder that is missing in a translation', () => {
    expect(compareCatalogs(english, readCatalog('remove = Entfernen', 'de'))).toEqual([
      'remove has the placeholders none, but English has name',
    ]);
  });

  it('finds a text that English does not have, and accepts a missing translation', () => {
    expect(compareCatalogs(english, readCatalog('sichern = Sichern', 'de'))).toEqual([
      'sichern does not exist in English',
    ]);
  });

  it('refuses a catalog with a syntax error', () => {
    expect(() => readCatalog('remove = { $name', 'de.ftl')).toThrow('de.ftl: this is not valid Fluent');
  });

  it.each([
    [`<Button aria-label="Close" className="wide" title={text('save')} />`, ['1: "Close"']],
    [`<Button\n  label={'Close'}\n/>`, [`2: 'Close'`]],
    // biome-ignore lint/suspicious/noTemplateCurlyInString: this is code that the check reads
    ['<Field hint={`Only ${count} left`} />', ['1: `Only ${count} left`']],
    [`notify({ kind: 'alarm', text: 'Saved' })`, [`1: 'Saved'`]],
    [`<p>{'Nothing here'}</p>`, [`1: 'Nothing here'`]],
    [`const name = isNew ? 'A new document' : text('save');`, [`1: 'A new document'`]],
    [`if (failed) return "the file is broken";`, ['1: "the file is broken"']],
    [`const state = isBusy ? 'Loading' : text('ready');`, [`1: 'Loading'`]],
    [`const tests = { is: 'Exact' };`, [`1: 'Exact'`]],
    [`<Button aria-label={isOpen ? 'close it' : text('open')} />`, [`1: 'close it'`]],
    [`<Row name="Total" />`, ['1: "Total"']],
  ])('finds the text in %s', (code, found) => {
    expect(textsInCode(code)).toEqual(found);
  });

  it.each([
    `throw new Error('This part needs AppProvider');`,
    `// Says "Nothing was saved" to the user.`,
    `/* It is 'A new document' then. */`,
    `const menu = { name: 'field-type', text: 'filter-no-type' };`,
    `<p className={styles.wide} translate="no">{'Depaper'}</p>`,
    `event.key === 'Escape' && getByRole('button')`,
    `import { Page } from './page.tsx';`,
    `<hr style={{ borderTop: '1px solid var(--line)' }} className="Wide line here" />`,
    `const hasFiles = types.includes('Files');`,
    `switch (event.key) { case 'Home': return first; }`,
    `const kind: 'Loading' | 'Ready' = state;`,
  ])('accepts %s', (code) => {
    expect(textsInCode(code)).toEqual([]);
  });
});

describe('a text with a new meaning', () => {
  const german = '# Ein Knopf.\nremove = { $name } entfernen\nsave = Sichern\n';
  const marked = markOld(german, 'save', 'Save');

  it('has an old translation, and nobody sees it', () => {
    expect(marked).toBe('# Ein Knopf.\nremove = { $name } entfernen\n# OLD: Save\nsave = Sichern\n');
    expect(write(shownMessages(marked, 'de'))).toBe('remove = { $name } entfernen\n');
    expect(translatedPercent(english, readCatalog(marked, 'de'))).toBe(50);
  });

  it('keeps the first mark and the comment of the translator', () => {
    expect(markOld(marked, 'save', 'Store')).toBe(marked);
    const both = markOld(german, 'remove', 'Remove { $name }');
    expect(both).toContain('# Ein Knopf.\n# OLD: Remove { $name }\nremove =');
    expect(confirmText(both, 'remove')).toBe(german);
  });

  it('is shown again when a translator confirms it', () => {
    expect(confirmText(marked, 'save')).toBe(german);
  });

  it('is on the list of the translator, with its comment', () => {
    expect(missingTexts(source, marked)).toBe('save = Save\n');
    expect(missingTexts(source, 'save = Sichern')).toBe('# A button.\nremove = Remove { $name }\n');
  });
});

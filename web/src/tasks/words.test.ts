import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { createLanguage } from '../text/catalog.ts';
import { operationText } from './words.ts';

it('names both older page operations and keeps an unknown name', () => {
  const english = createLanguage('en');
  const source = readFileSync(new URL('../../locales/de.ftl', import.meta.url), 'utf8');
  const german = createLanguage('de', source);
  expect(operationText(english, 'split')).toBe('Document split');
  expect(operationText(english, 'delete_pages')).toBe('Pages removed');
  expect(operationText(german, 'split')).toBe('Dokument aufgeteilt');
  expect(operationText(german, 'delete_pages')).toBe('Seiten entfernt');
  expect(operationText(german, 'future_method')).toContain('future_method');
});

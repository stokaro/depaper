import { describe, expect, it } from 'vitest';
import { safeLink } from './safe-link.ts';

describe('an address becomes a link', () => {
  it.each([
    'https://example.test/a?b=1#c',
    'http://example.test/',
    'mailto:a@example.test',
    'tel:+491234',
    ' https://example.test/',
    'HTTPS://example.test/',
  ])('with a harmless scheme: %j', (text) => {
    expect(safeLink(text)).toBe(new URL(text).href);
  });

  it.each([
    'javascript:alert(1)',
    ' JaVaScRiPt:alert(1)',
    'java\nscript:alert(1)',
    '\u0001javascript:alert(1)',
    'data:text/html,<script>alert(1)</script>',
    'file:///x',
    'vbscript:x',
    'blob:https://example.test/1',
    'view-source:https://example.test/',
    '//example.test/',
    '/documents',
    'example.test',
    'https://',
    '',
  ])('and never otherwise: %j', (text) => {
    expect(safeLink(text)).toBeUndefined();
  });
});

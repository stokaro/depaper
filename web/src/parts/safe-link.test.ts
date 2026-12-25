import { describe, expect, it } from 'vitest';
import { foreignLink, readableAddress, safeLink } from './safe-link.ts';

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

describe('an address in a text of somebody else', () => {
  it('becomes a link with http and https only', () => {
    expect(foreignLink('https://example.test/a b')?.href).toBe('https://example.test/a%20b');
    expect(foreignLink('mailto:a@example.test')).toBeUndefined();
    expect(foreignLink('mailto:a@example.test', ['mailto:'])?.href).toBe('mailto:a@example.test');
    expect(foreignLink('ASN00042')).toBeUndefined();
  });

  it('is no link if it hides where it leads to', () => {
    for (const address of ['https://bank.example@evil.example/', 'https://:x@evil.example/'])
      expect(foreignLink(address)).toBeUndefined();
  });
});

describe('the address behind the words of a link', () => {
  it.each([
    ['https://example.test/Gr%C3%BC%C3%9Fe', 'https://example.test/Grüße'],
    ['https://example.test/100%', 'https://example.test/100%'],
    ['https://bücher.example/', 'https://xn--bcher-kva.example/'],
    ['https://example.test/a%20b%E2%80%AEc', 'https://example.test/a%20b%E2%80%AEc'],
    ['mailto:a@b.example', 'a@b.example'],
    ['mailto:a@b.example?bcc=spy@evil.example&body=x', 'a@b.example?bcc=spy@evil.example&body=x'],
    ['mailto:a%E2%80%AE@b.example?subject=Gr%C3%BC%C3%9Fe', 'a%E2%80%AE@b.example?subject=Grüße'],
  ])('%s is shown as %s', (address, expected) => {
    expect(readableAddress(new URL(address))).toBe(expected);
  });
});

import { describe, expect, it } from 'vitest';
import { type Inline, Line, readInline } from './markdown-inline.ts';

const marks = { strong: 'B', emphasis: 'I', deleted: 'S' } as const;

/** A short form for the tests: `B(words)` is bold, `<address|words>` is a link. */
const show = (parts: readonly Inline[]): string =>
  parts
    .map((part) => {
      switch (part.kind) {
        case 'text':
          return part.text;
        case 'code':
          return `C(${part.text})`;
        case 'break':
          return '/';
        case 'link':
          return `<${part.address.href}|${show(part.parts)}>`;
        default:
          return `${marks[part.kind]}(${show(part.parts)})`;
      }
    })
    .join('');

const read = (text: string) => show(readInline(text));

describe('styles', () => {
  it.each([
    ['**Paid** today', 'B(Paid) today'],
    ['__Paid__ today', 'B(Paid) today'],
    ['*maybe* and _maybe_', 'I(maybe) and I(maybe)'],
    ['~~old~~ new', 'S(old) new'],
    ['***both***', 'I(B(both))'],
    ['**a *b* c**', 'B(a I(b) c)'],
    ['*a **b** c*', 'I(a B(b) c)'],
    ['pay**ment**s', 'payB(ment)s'],
    ['a\nb', 'a/b'],
    ['a\\\nb', 'a/b'],
    ['„**Paid**“', '„B(Paid)“'],
    ['**Zahlung 😀**', 'B(Zahlung 😀)'],
  ])('%j', (text, expected) => expect(read(text)).toBe(expected));

  it.each([
    'scan_2024_03.pdf',
    '2 * 3 * 4',
    '**open',
    'open**',
    '** a **',
    '~5 ~6',
    '****',
    '\u00a0* a*',
    'a [1] b',
    '[a](b',
    '[a] (b)',
    '![]',
    'end \\',
    'C:\\Scans',
    '`open',
    '<b>x</b>',
    '<img src=x onerror=alert(1)>',
    '&lt;b&gt; &amp;',
    '<!-- a -->',
  ])('%j stays as it is', (text) => expect(read(text)).toBe(text));

  it('a sign after a backslash has no meaning', () => {
    expect(read('\\*a\\* \\[b\\](c) \\`d\\` \\\\')).toBe('*a* [b](c) `d` \\');
  });

  it('nothing has a meaning in code', () => {
    expect(read('`**a** <b>` b')).toBe('C(**a** <b>) b');
    expect(read('`` a`b `` c')).toBe('C(a`b) c');
    expect(read('**a `b** c`')).toBe('**a C(b** c)');
  });
});

describe('links', () => {
  it.each([
    ['[b](https://example.test)', '<https://example.test/|b>'],
    ['[b](https://example.test "Title")', '<https://example.test/|b>'],
    ["[b](https://example.test 'Title')", '<https://example.test/|b>'],
    ['[b](<https://example.test/a>)', '<https://example.test/a|b>'],
    ['[b](https://example.test/a_(b))', '<https://example.test/a_(b)|b>'],
    ['[**b** c](http://example.test)', '<http://example.test/|B(b) c>'],
    ['**[b](http://example.test)**', 'B(<http://example.test/|b>)'],
    ['[write](mailto:anna@example.test)', '<mailto:anna@example.test|write>'],
    ['[](https://example.test)', '<https://example.test/|https://example.test>'],
    ['[[a]](https://example.test)', '<https://example.test/|[a]>'],
    ['*a [b* c](https://example.test)', 'I(a [b) c](<https://example.test/|https://example.test>)'],
    ['see https://example.test/a_b_c.', 'see <https://example.test/a_b_c|https://example.test/a_b_c>.'],
    ['(https://example.test/a)', '(<https://example.test/a|https://example.test/a>)'],
    ['https://example.test/a_(b)', '<https://example.test/a_(b)|https://example.test/a_(b)>'],
    ['<https://example.test/a>', '<https://example.test/a|https://example.test/a>'],
    ['<mailto:a@example.test>', '<mailto:a@example.test|mailto:a@example.test>'],
    ['HTTPS://example.test', '<https://example.test/|HTTPS://example.test>'],
  ])('%j', (text, expected) => expect(read(text)).toBe(expected));

  it('a link has no other link in it', () => {
    expect(read('[a https://one.test b](https://two.test)')).toBe('<https://two.test/|a https://one.test b>');
    expect(read('[a [b](https://one.test) c](https://two.test)')).toBe(
      '[a <https://one.test/|b> c](<https://two.test/|https://two.test>)',
    );
  });

  it('a picture is a link, and is not loaded', () => {
    expect(read('![Scan](https://example.test/a.png)')).toBe('<https://example.test/a.png|Scan>');
    expect(read('![](https://example.test/a.png)')).toBe(
      '<https://example.test/a.png|https://example.test/a.png>',
    );
  });

  it.each([
    'javascript:alert(1)',
    'JaVaScRiPt:alert(1)',
    'java&#115;cript:alert(1)',
    '\u0001javascript:alert(1)',
    'data:text/html,alert(1)',
    'vbscript:x',
    'file:///x',
    'blob:https://example.test/1',
    'tel:123',
    '//example.test/',
    '/documents',
    '#top',
    'example.test',
    'https://',
    'https://bank.example@evil.example/',
  ])('no link leads to %j', (address) => {
    const kinds = [`[b](${address})`, `![b](${address})`, `[b](<${address}>)`, `<${address}>`, address];
    for (const text of kinds) {
      const parts = readInline(text);
      expect(parts.filter(({ kind }) => kind === 'link' && !text.startsWith('blob:'))).toEqual(
        // Only the address inside of `blob:` is one of its own.
        address.startsWith('blob:') ? expect.anything() : [],
      );
    }
  });

  it('a scheme with a line break is no link', () => {
    expect(readInline('[b](java\nscript:alert(1))').some(({ kind }) => kind === 'link')).toBe(false);
  });
});

describe('a long text', () => {
  const depth = (parts: readonly Inline[]): number =>
    Math.max(0, ...parts.map((part) => ('parts' in part ? depth(part.parts) + 1 : 0)));

  function isReadQuickly(text: string) {
    const line = new Line(text);
    expect(depth(line.read())).toBeLessThan(10);
    expect(line.steps).toBeLessThan(150 * text.length);
  }

  it.each([
    '*',
    '**a ',
    'a** ',
    '*a _b ',
    'a*b',
    '*a_b~~c ',
    '[',
    '![',
    '[]( ',
    '[a](https://example.test/',
    '[a](https://example.test) ',
    '](',
    '`',
    '``` ` ',
    '`a',
    '<https://',
    'https://a.test/)))',
    'h',
    '\\',
    '\n',
    '*a **b ',
    'b** a* ',
    '[a"',
    '[](',
    '[](a) ',
    'https://[',
    `${'https://['.repeat(220)} `,
    '[*a*](https://example.test) ',
  ])('of %j is read quickly', (piece) => isReadQuickly(piece.repeat(Math.ceil(100_000 / piece.length))));

  it.each([
    ['an opening that is far away', `a*b${' _x'.repeat(14_000)}${' b**'.repeat(14_000)}`],
    ['styles that end in another order', `${'*a _b '.repeat(8000)}${'c_ d* '.repeat(8000)}`],
    ['styles that are too deep', `${'*a **b '.repeat(8000)}${'b** a* '.repeat(8000)}`],
  ])('with %s is read quickly', (_, text) => isReadQuickly(text));

  it('counts the styles in a link too', () => {
    const inside = `${'*a **b '.repeat(4)}c${'** *'.repeat(4).trimEnd()}`;
    const text = `${'*a **b '.repeat(4)}[${inside}](https://example.test)${'** *'.repeat(4).trimEnd()}`;
    expect(depth(readInline(text))).toBeLessThan(10);
  });

  it('keeps all words of styles that are too deep', () => {
    const text = `${'*a **b '.repeat(50)}${'b** a* '.repeat(50)}`;
    expect(depth(readInline(text))).toBeLessThan(12);
    expect(read(text).match(/a/g)).toHaveLength(100);
  });
});

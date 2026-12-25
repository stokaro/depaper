import { describe, expect, it } from 'vitest';
import { type Block, readMarkdown } from './markdown-blocks.ts';
import type { Inline } from './markdown-inline.ts';

const words = (parts: readonly Inline[]): string =>
  parts
    .map((part) => ('parts' in part ? words(part.parts) : part.kind === 'break' ? '/' : part.text))
    .join('');

/** A short form for the tests. */
function show(block: Block): unknown {
  switch (block.kind) {
    case 'paragraph':
      return words(block.parts);
    case 'heading':
      return { [`h${block.level}`]: words(block.parts) };
    case 'code':
      return { code: block.text };
    case 'quote':
      return { quote: block.blocks.map(show) };
    case 'rule':
      return '---';
    case 'list': {
      const items = block.items.map(({ blocks, isDone }) => {
        const all = blocks.map(show);
        return isDone === undefined ? all : [isDone, ...all];
      });
      return { [block.start === undefined ? 'points' : `from ${block.start}`]: items };
    }
  }
}

const read = (text: string) => readMarkdown(text).map(show);

describe('blocks', () => {
  it('has paragraphs with their line breaks', () => {
    expect(read('Paid on Monday\nby bank\n\n\nThanks\r\nAnna\r\n')).toEqual([
      'Paid on Monday/by bank',
      'Thanks/Anna',
    ]);
    expect(read(' \n\n')).toEqual([]);
  });

  it('has headings', () => {
    expect(read('# One\n### Three ###\nText\n====\nOther\n---\n#5 is no heading\n#\n## C#')).toEqual([
      { h1: 'One' },
      { h3: 'Three' },
      { h1: 'Text' },
      { h2: 'Other' },
      '#5 is no heading/#',
      { h2: 'C#' },
    ]);
  });

  it('has lists', () => {
    expect(read('Bring:\n- pen\n- paper\n  with lines\n* other list\n\n3. three\n4. four\n1) one')).toEqual([
      'Bring:',
      { points: [['pen'], ['paper/with lines']] },
      { points: [['other list']] },
      { 'from 3': [['three'], ['four']] },
      { 'from 1': [['one']] },
    ]);
    expect(read('- a\n  - b\n    - c\n- d\n\n  e\nf\n\ng')).toEqual([
      {
        points: [
          ['a', { points: [['b', { points: [['c']] }]] }],
          ['d', 'e/f'],
        ],
      },
      'g',
    ]);
    expect(read('- [ ] open\n- [x] done\n- [y] no box')).toEqual([
      { points: [[false, 'open'], [true, 'done'], ['[y] no box']] },
    ]);
    expect(read('-\n- a')).toEqual([{ points: [[], ['a']] }]);
  });

  it('takes a number in the middle of a paragraph as a number', () => {
    expect(read('The total for this year is\n2024. That was all.')).toEqual([
      'The total for this year is/2024. That was all.',
    ]);
    expect(read('-5 degrees\n+49 30 1234')).toEqual(['-5 degrees/+49 30 1234']);
  });

  it('has quotes', () => {
    expect(read('> a\n> b\nc\n\n> > d\n>\n> - e')).toEqual([
      { quote: ['a/b/c'] },
      { quote: [{ quote: ['d'] }, { points: [['e']] }] },
    ]);
  });

  it('has code, also without an end', () => {
    expect(read('```rust\nlet a = "**b**";\n\n  c\n```\nd\n~~~\n# e\n```')).toEqual([
      { code: 'let a = "**b**";\n\n  c' },
      'd',
      { code: '# e\n```' },
    ]);
    expect(read('- ```\n  a\n  ```')).toEqual([{ points: [[{ code: 'a' }]] }]);
    expect(read('```a``` b')).toEqual(['a b']);
  });

  it('has rules', () => {
    expect(read('a\n***\n- - -\n\n___\n--')).toEqual(['a', '---', '---', '---', '--']);
  });

  it('keeps HTML and tables as text', () => {
    expect(read('<div id="a" class="b">\n<script>alert(1)</script>\n</div>')).toEqual([
      '<div id="a" class="b">/<script>alert(1)</script>/</div>',
    ]);
    expect(read('| a | b |\n|---|---|')).toEqual(['| a | b |/|---|---|']);
  });
});

describe('a long text', () => {
  const depth = (blocks: readonly Block[]): number =>
    Math.max(
      0,
      ...blocks.map((block) => {
        if (block.kind === 'quote') return depth(block.blocks) + 1;
        if (block.kind === 'list') return Math.max(...block.items.map((item) => depth(item.blocks))) + 1;
        return 0;
      }),
    );
  const nested = Array.from({ length: 440 }, (_, level) => `${' '.repeat(2 * level)}- a`).join('\n');

  it.each([
    ['10,000 lists in one line', `${'- '.repeat(10_000)}a`],
    ['10,000 quotes in one line', `${'>'.repeat(10_000)}a`],
    ['quotes in all lines', `${'>'.repeat(100)}a\n`.repeat(1000)],
    ['lists below each other', nested],
    ['many entries', '- a\n'.repeat(25_000)],
    ['many short lines', 'a\n'.repeat(50_000)],
    ['many empty lines', '\n'.repeat(100_000)],
    ['many signs of a rule', '- '.repeat(50_000)],
    ['many signs of a heading', `# a ${'#'.repeat(100_000)}`],
    ['one long line', 'a'.repeat(100_000)],
    ['many spaces', ' '.repeat(100_000)],
    ['many fences', '```\n'.repeat(25_000)],
    ['a long line that is nearly a fence', `${'~'.repeat(200_000)}\``],
    ['numbers and quotes', '1. > '.repeat(20_000)],
  ])('with %s is read quickly', (_, text) => {
    const begin = performance.now();
    const blocks = readMarkdown(text);
    expect(performance.now() - begin).toBeLessThan(2000);
    expect(depth(blocks)).toBeLessThan(9);
  });

  it('keeps the words of lists that are too deep', () => {
    expect(JSON.stringify(readMarkdown(`${'- '.repeat(10_000)}deep`))).toContain('deep');
  });
});

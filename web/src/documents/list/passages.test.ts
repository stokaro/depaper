import { describe, expect, it } from 'vitest';
import { readPassage, relevance } from './passages.ts';

describe('a found passage', () => {
  it('has marked words', () => {
    expect(readPassage('The <b>water</b> bill')).toEqual([
      { text: 'The ', isMarked: false },
      { text: 'water', isMarked: true },
      { text: ' bill', isMarked: false },
    ]);
  });

  it('shows the marks of a document as text', () => {
    expect(readPassage('a &lt;i&gt; &amp;amp; &#x27;b&#39; <b>c</b>')).toEqual([
      { text: "a <i> &amp; 'b' ", isMarked: false },
      { text: 'c', isMarked: true },
    ]);
    expect(readPassage('<script>x</script>')).toEqual([{ text: '<script>x</script>', isMarked: false }]);
    expect(readPassage('&nonsense; &#x110000;')[0]?.text).toBe('&nonsense; &#x110000;');
  });
});

it('the relevance has its limits at 0.3 and 0.7', () => {
  expect([0, 0.29, 0.3, 0.69, 0.7, 1].map(relevance)).toEqual([
    'low',
    'low',
    'medium',
    'medium',
    'high',
    'high',
  ]);
});

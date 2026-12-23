const before = 40;
const longest = 200;

/** The part of a long text where it begins to differ from the other one. A short text stays whole. */
export function placeOfDifference(text: string, other: string): string {
  if (text.length <= longest) return text;
  let first = 0;
  while (first < text.length && text[first] === other[first]) first += 1;
  // Whole words are easier to read. A text without spaces is cut anywhere.
  const wanted = Math.max(0, Math.min(first - before, text.length - longest));
  const space = wanted > 0 ? text.indexOf(' ', wanted) + 1 : 0;
  const start = space > 0 && space <= first ? space : wanted;
  const end = start + longest;
  return `${start > 0 ? '…' : ''}${text.slice(start, end)}${end < text.length ? '…' : ''}`;
}

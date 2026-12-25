import { foreignLink } from './safe-link.ts';

/** Everything that can stand in a line of Markdown. */
export type Inline =
  | { kind: 'text' | 'code'; text: string }
  | { kind: 'strong' | 'emphasis' | 'deleted'; parts: Inline[] }
  | { kind: 'link'; address: URL; parts: Inline[] }
  | { kind: 'break' };

type Style = 'strong' | 'emphasis' | 'deleted';

/** No real text needs more styles inside of each other, and a browser needs much memory for each of them. */
const deepest = 8;

/** The search for the end of an address stops here. A text with many open brackets would take too long. */
const longestAddress = 2048;

/** What each number of signs means. */
const styles: Readonly<Record<string, readonly [one: Style | undefined, two: Style]>> = {
  '*': ['emphasis', 'strong'],
  _: ['emphasis', 'strong'],
  '~': [undefined, 'deleted'],
};

const readAddress = (text: string) => foreignLink(text, ['http:', 'https:', 'mailto:']);

const isSpace = (sign: string | undefined) => sign === undefined || /\s/.test(sign);
const isPunctuation = (sign: string | undefined) => sign !== undefined && /[\p{P}\p{S}]/u.test(sign);
const isWord = (sign: string | undefined) => !isSpace(sign) && !isPunctuation(sign);

const words = /[^\\`*_~[\]!<\nhH]+/y;
const signs = /([`*_~])\1*/y;
const bareAddress = /https?:\/\/[^\s<>]+/iy;
const boxedAddress = /<((?:https?:\/\/|mailto:)[^\s<>]+)>/iy;
const linkTitle = /[ \n]{1,9}(?:"[^"]{0,500}"|'[^']{0,500}')/y;

function matchAt(pattern: RegExp, text: string, at: number): RegExpExecArray | null {
  pattern.lastIndex = at;
  return pattern.exec(text);
}

/** An address inside of a sentence ends before the signs of the sentence. */
function withoutSigns(address: string): string {
  let open = 0;
  for (const sign of address) open += sign === '(' ? 1 : sign === ')' ? -1 : 0;
  let end = address.length;
  for (; end > 0; end -= 1) {
    const last = address[end - 1] ?? '';
    if (last === ')' && open < 0) open += 1;
    else if (!'.,:;!?\'"*_~'.includes(last)) break;
  }
  return address.slice(0, end);
}

/** Reads `(address "title")`, and says where it ends. */
function readTarget(text: string, at: number): { address: string; end: number } | undefined {
  if (text[at] !== '(') return undefined;
  const from = at + 1;
  let end = from;
  for (let open = 0; end - from <= longestAddress; end += 1) {
    const sign = text[end];
    if (isSpace(sign) || (sign === ')' && open === 0)) break;
    open += sign === '(' ? 1 : sign === ')' ? -1 : 0;
  }
  const given = text.slice(from, end);
  const address = given.startsWith('<') && given.endsWith('>') ? given.slice(1, -1) : given;
  end += matchAt(linkTitle, text, end)?.[0].length ?? 0;
  return text[end] === ')' ? { address, end: end + 1 } : undefined;
}

/** A link inside of a link would be two targets for one press. */
const withoutLinks = (parts: readonly Inline[]): Inline[] =>
  parts.flatMap((part) => {
    if (!('parts' in part)) return part;
    const inside = withoutLinks(part.parts);
    return part.kind === 'link' ? inside : { ...part, parts: inside };
  });

/** Joins the texts beside each other. */
function joined(parts: readonly Inline[]): Inline[] {
  const all: Inline[] = [];
  let run: string[] = [];
  const end = () => {
    if (run.length) all.push({ kind: 'text', text: run.join('') });
    run = [];
  };
  for (const part of parts) {
    if (part.kind === 'text') run.push(part.text);
    else {
      end();
      all.push(part);
    }
  }
  end();
  return all;
}

/** Signs such as `**` that can begin a style. They are a text until the end of the style comes. */
interface Opening {
  sign: string;
  count: number;
  /** The same signs could also end a style. */
  isBoth: boolean;
  place: number;
}

class Line {
  private readonly parts: Inline[] = [];
  private readonly depths = new WeakMap<Inline, number>();
  private readonly openings: Opening[] = [];
  /** How many of them there are with each sign. */
  private readonly waiting = new Map<string, number>();
  /** The brackets that can still begin a link. */
  private brackets: { place: number; openings: number }[] = [];
  private readonly codeEnds = new Map<number, number[]>();
  private at = 0;
  private readonly text: string;

  constructor(text: string) {
    this.text = text;
    for (const { 0: run, index } of text.matchAll(/`+/g)) {
      const places = this.codeEnds.get(run.length);
      if (places) places.push(index);
      else this.codeEnds.set(run.length, [index]);
    }
    for (const places of this.codeEnds.values()) places.reverse();
  }

  read(): Inline[] {
    while (this.at < this.text.length) this.step();
    return joined(this.parts);
  }

  private step() {
    const { text, at } = this;
    const sign = text[at] ?? '';
    const next = text[at + 1];
    switch (sign) {
      case '\\':
        if (next === '\n') return this.breakLine(2);
        return next !== undefined && /[!-/:-@[-`{-~]/.test(next) ? this.take(next, 2) : this.take(sign);
      case '\n':
        return this.breakLine(1);
      case '`':
        return this.code();
      case '*':
      case '_':
      case '~':
        return this.style(sign);
      case '!':
        // A picture is not loaded. Its address is a link, and its description is the text of the link.
        return next === '[' ? this.bracket('![') : this.take(sign);
      case '[':
        return this.bracket(sign);
      case ']':
        return this.link();
      case '<':
        return this.address(matchAt(boxedAddress, text, at)?.[1], 2);
      case 'h':
      case 'H': {
        const found = isWord(text[at - 1]) ? undefined : matchAt(bareAddress, text, at)?.[0];
        return this.address(found && withoutSigns(found), 0);
      }
      default:
        return this.take(matchAt(words, text, at)?.[0] ?? sign);
    }
  }

  private take(words: string, length = words.length) {
    this.parts.push({ kind: 'text', text: words });
    this.at += length;
  }

  private breakLine(length: number) {
    this.parts.push({ kind: 'break' });
    this.at += length;
  }

  private address(text: string | undefined, signs: number) {
    const address = text === undefined ? undefined : readAddress(text);
    if (!text || !address) return this.take(this.text[this.at] ?? '');
    this.parts.push({ kind: 'link', address, parts: [{ kind: 'text', text }] });
    this.at += text.length + signs;
  }

  private code() {
    const { length } = matchAt(signs, this.text, this.at)?.[0] ?? '`';
    const from = this.at + length;
    const ends = this.codeEnds.get(length) ?? [];
    while ((ends.at(-1) ?? from) < from) ends.pop();
    const end = ends.at(-1);
    if (end === undefined) return this.take('`'.repeat(length));
    const inside = this.text.slice(from, end).replaceAll('\n', ' ');
    // One space on both sides belongs to the signs, so that the code itself can begin with one.
    const hasSpaces = inside.startsWith(' ') && inside.endsWith(' ') && inside.trim() !== '';
    this.parts.push({ kind: 'code', text: hasSpaces ? inside.slice(1, -1) : inside });
    this.at = end + length;
  }

  private bracket(signs: string) {
    this.brackets.push({ place: this.parts.length, openings: this.openings.length });
    this.take(signs);
  }

  private link() {
    const bracket = this.brackets.pop();
    const target = bracket && readTarget(this.text, this.at + 1);
    const address = target && readAddress(target.address);
    if (!bracket || !target || !address) return this.take(']');
    this.forget(bracket.openings);
    const inside = joined(withoutLinks(this.parts.splice(bracket.place + 1)));
    this.parts.pop();
    const parts: Inline[] = inside.length ? inside : [{ kind: 'text', text: target.address }];
    this.wrap({ kind: 'link', address, parts });
    // Brackets around a link are a text.
    this.brackets = [];
    this.at = target.end;
  }

  /** Adds something with other parts in it. */
  private wrap(part: Extract<Inline, { parts: Inline[] }>) {
    this.depths.set(part, this.depthOf(part.parts) + 1);
    this.parts.push(part);
  }

  private depthOf(parts: readonly Inline[]): number {
    return parts.reduce((most, part) => Math.max(most, this.depths.get(part) ?? 0), 0);
  }

  /** The openings from this one on stay a text. */
  private forget(from: number) {
    for (const { sign } of this.openings.splice(from)) {
      this.waiting.set(sign, (this.waiting.get(sign) ?? 0) - 1);
    }
  }

  private open(opening: Opening) {
    this.openings.push(opening);
    this.waiting.set(opening.sign, (this.waiting.get(opening.sign) ?? 0) + 1);
    this.parts.push({ kind: 'text', text: opening.sign.repeat(opening.count) });
  }

  /** `*`, `_` or `~`, once or several times. They end a style, begin one, or have no meaning. */
  private style(sign: string) {
    const count = matchAt(signs, this.text, this.at)?.[0].length ?? 1;
    const [before, after] = [this.text[this.at - 1], this.text[this.at + count]];
    const isLeft = !isSpace(after) && (!isPunctuation(after) || !isWord(before));
    const isRight = !isSpace(before) && (!isPunctuation(before) || !isWord(after));
    // A name such as `scan_2024_03` has no style in it.
    const opens = isLeft && (sign !== '_' || !isRight || isPunctuation(before));
    const closes = isRight && (sign !== '_' || !isLeft || isPunctuation(after));
    this.at += count;
    const left = closes ? this.close(sign, count, opens) : count;
    if (left === 0) return;
    if (opens) this.open({ sign, count: left, isBoth: closes, place: this.parts.length });
    else this.parts.push({ kind: 'text', text: sign.repeat(left) });
  }

  /** Ends as many styles as these signs can, and returns how many signs are left. */
  private close(sign: string, count: number, opens: boolean): number {
    let left = count;
    while (left > 0 && this.waiting.get(sign)) {
      const index = this.openings.findLastIndex((opening) => opening.sign === sign);
      const opening = this.openings[index];
      if (!opening) break;
      // The rule of three from CommonMark, for signs that could be both.
      const isEven = opening.count % 3 === 0 && left % 3 === 0;
      if ((opening.isBoth || opens) && (opening.count + left) % 3 === 0 && !isEven) break;
      const size = opening.count >= 2 && left >= 2 ? 2 : 1;
      const kind = styles[sign]?.[size - 1];
      this.forget(index);
      if (!kind || this.depthOf(this.parts.slice(opening.place + 1)) >= deepest) break;
      const parts = joined(this.parts.splice(opening.place + 1));
      this.parts.pop();
      while ((this.brackets.at(-1)?.place ?? -1) > opening.place) this.brackets.pop();
      if (opening.count > size) this.open({ ...opening, count: opening.count - size });
      this.wrap({ kind, parts });
      left -= size;
    }
    return left;
  }
}

/**
 * Reads the styles, the links and the code of a paragraph. It goes from left to right, and never looks at the
 * same part of a long text again and again. What has no meaning stays as it was typed, also HTML.
 */
export const readInline = (text: string): Inline[] => new Line(text).read();

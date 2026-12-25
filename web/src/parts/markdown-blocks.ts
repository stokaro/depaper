import { type Inline, readInline } from './markdown-inline.ts';

export interface ListItem {
  blocks: Block[];
  /** Only for an entry that begins with `[ ]` or `[x]`. */
  isDone?: boolean;
}

/** The parts of a text below each other. */
export type Block =
  | { kind: 'paragraph'; parts: Inline[] }
  | { kind: 'heading'; level: number; parts: Inline[] }
  | { kind: 'code'; text: string }
  | { kind: 'quote'; blocks: Block[] }
  /** `start` is the number of the first entry. A list without it has points. */
  | { kind: 'list'; start?: number; items: ListItem[] }
  | { kind: 'rule' };

/** Lists and quotes deeper than this are a text. Each level costs time and place on the screen. */
const deepest = 8;

const isBlank = (line: string) => line.trim() === '';
const indentOf = (line: string) => line.length - line.trimStart().length;

const quote = /^ {0,3}> ?/;
/** The signs have to end where the pattern says. Else it would try each shorter number of them. */
const fence = /^ {0,3}(`{3,}(?!`)|~{3,}(?!~))([^`]*)$/;
const heading = /^ {0,3}(#{1,6}) +[^ #]/;
const underline = /^ {0,3}(=+|-+) *$/;
const marker = /^( {0,3})([-+*]|(\d{1,9})[.)])( +|$)/;
const task = /^\[([ xX])\] /;

/** Three or more of the same sign, with any number of spaces. */
function isRule(line: string): boolean {
  if (indentOf(line) > 3) return false;
  const signs = line.replaceAll(' ', '');
  const [first] = signs;
  return signs.length > 2 && !!first && '*-_'.includes(first) && signs === first.repeat(signs.length);
}

interface Marker {
  /** Another sign begins another list. */
  sign: string;
  start: number | undefined;
  width: number;
}

function markerOf(line: string): Marker | undefined {
  const found = isRule(line) ? undefined : marker.exec(line);
  if (!found) return undefined;
  const [all, , sign = '', number] = found;
  return {
    sign: sign.slice(-1),
    start: number === undefined ? undefined : Number(number),
    width: isBlank(line.slice(all.length)) ? all.trimEnd().length + 1 : all.length,
  };
}

/** Whether this line ends the paragraph above it. A number at the start of a line is mostly no list. */
function interrupts(line: string): boolean {
  if (quote.test(line) || fence.test(line) || heading.test(line) || isRule(line)) return true;
  const found = markerOf(line);
  return !!found && (found.start ?? 1) === 1 && !isBlank(line.slice(found.width));
}

/** `## Title ##` is the same as `## Title`. */
function titleOf(line: string): string {
  const title = line.trimStart().replace(/^#+/, '').trim();
  let end = title.length;
  while (title[end - 1] === '#') end -= 1;
  return end === 0 || title[end - 1] === ' ' ? title.slice(0, end).trimEnd() : title;
}

class Reader {
  private at = 0;
  private readonly blocks: Block[] = [];
  private readonly lines: readonly string[];
  private readonly depth: number;

  constructor(lines: readonly string[], depth: number) {
    this.lines = lines;
    this.depth = depth;
  }

  read(): Block[] {
    while (this.at < this.lines.length) {
      const block = this.next();
      if (block) this.blocks.push(block);
    }
    return this.blocks;
  }

  private get line(): string {
    return this.lines[this.at] ?? '';
  }

  private next(): Block | undefined {
    const { line } = this;
    if (isBlank(line)) {
      this.at += 1;
      return undefined;
    }
    const start = fence.exec(line);
    if (start) return this.code(start[1] ?? '', indentOf(line));
    const [, level] = heading.exec(line) ?? [];
    if (level || isRule(line)) this.at += 1;
    if (level) return { kind: 'heading', level: level.length, parts: readInline(titleOf(line)) };
    if (isRule(line)) return { kind: 'rule' };
    if (this.depth < deepest) {
      if (quote.test(line)) return this.quote();
      const first = markerOf(line);
      if (first) return this.list(first);
    }
    return this.paragraph();
  }

  /** The lines up to the end of the part in which they are. */
  private inside = (lines: readonly string[]) => new Reader(lines, this.depth + 1).read();

  private code(signs: string, indent: number): Block {
    this.at += 1;
    const from = this.at;
    const isEnd = (line: string) => {
      const end = line.trim();
      return end.length >= signs.length && end === signs.slice(0, 1).repeat(end.length);
    };
    while (this.at < this.lines.length && !isEnd(this.line)) this.at += 1;
    const lines = this.lines.slice(from, this.at);
    this.at += 1;
    return {
      kind: 'code',
      text: lines.map((line) => line.slice(Math.min(indent, indentOf(line)))).join('\n'),
    };
  }

  /** A line without the sign still belongs to the paragraph that it goes on with. */
  private goesOn = (before: string | undefined) =>
    before !== undefined && !isBlank(before) && !isBlank(this.line) && !interrupts(this.line);

  private quote(): Block {
    const lines: string[] = [];
    while (this.at < this.lines.length && (quote.test(this.line) || this.goesOn(lines.at(-1)))) {
      lines.push(this.line.replace(quote, ''));
      this.at += 1;
    }
    return { kind: 'quote', blocks: this.inside(lines) };
  }

  private list(first: Marker): Block {
    const items: ListItem[] = [];
    for (let next: Marker | undefined = first; next?.sign === first.sign; next = markerOf(this.line)) {
      items.push(this.item(next));
    }
    return { kind: 'list', items, ...(first.start !== undefined && { start: first.start }) };
  }

  private item({ width }: Marker): ListItem {
    const lines = [this.line.slice(width)];
    this.at += 1;
    while (this.at < this.lines.length) {
      const { line } = this;
      if (indentOf(line) >= width || isBlank(line)) lines.push(line.slice(width));
      else if (this.goesOn(lines.at(-1)) && !markerOf(line)) lines.push(line.trimStart());
      else break;
      this.at += 1;
    }
    const [begin = ''] = lines;
    const box = task.exec(begin);
    if (!box) return { blocks: this.inside(lines) };
    return { blocks: this.inside([begin.slice(4), ...lines.slice(1)]), isDone: box[1] !== ' ' };
  }

  private paragraph(): Block {
    const lines = [this.line.trim()];
    this.at += 1;
    while (this.at < this.lines.length && !isBlank(this.line)) {
      const under = underline.exec(this.line);
      if (under) {
        this.at += 1;
        const level = under[1]?.startsWith('=') ? 1 : 2;
        return { kind: 'heading', level, parts: readInline(lines.join('\n')) };
      }
      if (interrupts(this.line)) break;
      lines.push(this.line.trim());
      this.at += 1;
    }
    return { kind: 'paragraph', parts: readInline(lines.join('\n')) };
  }
}

/**
 * Reads the part of Markdown that people use in notes: paragraphs, headings, lists, quotes, code, styles and
 * links. HTML, pictures and everything else stays a text. The result is data, and nobody makes HTML of it.
 */
export const readMarkdown = (text: string): Block[] =>
  new Reader(text.replace(/\r\n?/g, '\n').replaceAll('\t', '    ').split('\n'), 0).read();

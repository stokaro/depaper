/** The lines of a log file, and how the page puts new ones behind them. */

export type Level = 'debug' | 'info' | 'warning' | 'error' | 'critical';

/** Lines of a file, the oldest first. Each one keeps its number while others come and go. */
export interface Lines {
  /** The number of the first line. It only counts what this page has seen. */
  first: number;
  /** `null` stands where lines can be missing. */
  lines: readonly (string | null)[];
}

/** A message with all its lines. */
export interface Message {
  /** The number of its first line. */
  id: number;
  level: Level | undefined;
  /** `null` is no message, but a place where some can be missing. */
  text: string | null;
}

/** `[time] [LEVEL] [source] …`, see docs/logs.md. */
const start = /^\[[^\]]*\] \[(DEBUG|INFO|WARNING|ERROR|CRITICAL)\] /;

/** Lines without a level belong to the message before them, for example the parts of an old error trace. */
export function messagesIn({ first, lines }: Lines): Message[] {
  const messages: Message[] = [];
  lines.forEach((line, index) => {
    const level = start.exec(line ?? '')?.[1]?.toLowerCase() as Level | undefined;
    const last = messages.at(-1);
    if (line === null && last?.text === null) return;
    if (line !== null && last && last.text !== null && !level) last.text += `\n${line}`;
    else messages.push({ id: first + index, level, text: line });
  });
  return messages;
}

/** So many equal lines say for sure that two answers belong together. A short line can be there twice. */
const enough = 50;

/**
 * Puts the end of the file behind the lines that the page has. Gives nothing if the two do not touch, because
 * more lines came in between, or because the file is a new one.
 */
export function joined(before: Lines, end: readonly string[], limit: number): Lines | undefined {
  const { first, lines } = before;
  if (!lines.length) return end.length ? undefined : before;
  const needed = Math.min(enough, lines.length);
  /** Whether the last lines are the same, if so many of `end` are new. */
  const touches = (count: number) => {
    const [mine, others] = [lines.length, end.length - count];
    for (let back = 1; back <= Math.min(mine, others); back++) {
      if (lines[mine - back] !== end[others - back]) return false;
    }
    return true;
  };
  for (let count = 0; end.length - count >= needed; count++) {
    if (!touches(count)) continue;
    if (count === 0) return before;
    const all = [...lines, ...end.slice(end.length - count)];
    const gone = Math.max(all.length - limit, 0);
    return { first: first + gone, lines: all.slice(gone) };
  }
  return undefined;
}

/** Lines that do not touch the ones before. One number is left out, so everybody sees that something can be missing. */
export const readAgain = (before: Lines | undefined, lines: readonly string[]): Lines => ({
  first: before ? before.first + before.lines.length + 1 : 0,
  lines,
});

/** The lines that somebody is reading, with everything new behind them. The first ones stay, so that nothing moves. */
export function withNews(shown: Lines, now: Lines): Lines {
  const [end, last] = [shown.first + shown.lines.length, now.first + now.lines.length];
  if (last <= end) return shown;
  const missing = Array.from({ length: Math.max(now.first - end, 0) }, () => null);
  return {
    first: shown.first,
    lines: [...shown.lines, ...missing, ...now.lines.slice(Math.max(end - now.first, 0))],
  };
}

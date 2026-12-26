/**
 * The periods in a query, such as `rent,created:"this month"`. A menu shows them, and the text field everything else.
 * The texts are the ones of saved views, so an old view has the same period here.
 */

/** The dates that have periods. */
export const dateNames = ['created', 'added'] as const;
export type DateName = (typeof dateNames)[number];

export const periods = {
  'last-week': '[-1 week to now]',
  'last-month': '[-1 month to now]',
  'last-quarter': '[-3 month to now]',
  'last-year': '[-1 year to now]',
  today: '"today"',
  yesterday: '"yesterday"',
  'this-month': '"this month"',
  'this-year': '"this year"',
  'previous-week': '"previous week"',
  'previous-month': '"previous month"',
  'previous-quarter': '"previous quarter"',
  'previous-year': '"previous year"',
} as const;
export type PeriodName = keyof typeof periods;
export const periodNames = Object.keys(periods) as PeriodName[];

interface Piece {
  /** As it stands in the query, also with spaces. */
  text: string;
  date?: DateName;
  period?: PeriodName;
}

const known = new Map<string, Required<Omit<Piece, 'text'>>>(
  dateNames.flatMap((date) =>
    periodNames.map((period) => [`${date}:${periods[period]}`, { date, period }] as const),
  ),
);

/** The parts between the commas. A comma in quotes or in brackets belongs to its part. */
function partsOf(query: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let isQuoted = false;
  let start = 0;
  for (const [index, sign] of [...query].entries()) {
    if (sign === '"') isQuoted = !isQuoted;
    else if (isQuoted) continue;
    else if ('[{('.includes(sign)) depth += 1;
    else if (']})'.includes(sign)) depth = Math.max(depth - 1, 0);
    else if (sign === ',' && !depth) {
      parts.push(sliceOf(query, start, index));
      start = index + 1;
    }
  }
  return [...parts, sliceOf(query, start)];
}

/** Counts whole signs, as the loop above does. */
const sliceOf = (query: string, start: number, end?: number) => [...query].slice(start, end).join('');

/** Only the first period of a date has a place in the menu. A second one stays in the text, where the user sees it. */
function piecesOf(query: string): Piece[] {
  const seen = new Set<DateName>();
  return partsOf(query).map((text) => {
    const found = known.get(text.trim());
    if (!found || seen.has(found.date)) return { text };
    seen.add(found.date);
    return { text, ...found };
  });
}

const written = (pieces: readonly Piece[]) =>
  pieces
    .map(({ text }) => text)
    .filter((text) => text.trim())
    .join(',');

/** What the text field shows: the query without the periods of the menu. */
export const restOf = (query = ''): string => written(piecesOf(query).filter(({ period }) => !period));

export const periodIn = (query = '', date: DateName): PeriodName | undefined =>
  piecesOf(query).find((piece) => piece.date === date)?.period;

/**
 * The query with another text. The periods stay, sign for sign. They stand in front of the text: an open quote or
 * bracket reaches to the end of the query, and would take a period behind it out of the menu.
 */
export const withRest = (query = '', rest: string): string =>
  written([...piecesOf(query).filter(({ period }) => period), { text: rest }]);

/** The query with another period for this date, or without one. A new one stands in front of the text too. */
export function withPeriod(query = '', date: DateName, period: PeriodName | undefined): string {
  const pieces = piecesOf(query);
  const next = period && { text: `${date}:${periods[period]}`, date, period };
  if (pieces.some((piece) => piece.date === date))
    return written(pieces.flatMap((piece) => (piece.date === date ? (next ?? []) : piece)));
  if (!next) return written(pieces);
  const place = pieces.findIndex((piece) => !piece.period);
  return written(pieces.toSpliced(place < 0 ? pieces.length : place, 0, next));
}

/** The same query with its parts in one order, for a comparison. All parts must be true, so their order means nothing. */
export const sameQuery = (query: string): string => {
  const pieces = piecesOf(query);
  const own = pieces.flatMap(({ date, period }) => (date && period ? `${date}:${periods[period]}` : []));
  return [restOf(query).trim(), ...own.sort()].filter(Boolean).join(',');
};

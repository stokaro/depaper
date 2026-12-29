import { turnOf } from '../bulk/pages.ts';

/** Same ceiling as the document processor. Never truncate the requested file. */
export const mayPlan = (count: number) => Number.isSafeInteger(count) && count > 0 && count <= 100_000;

export interface Sheet {
  page: number;
  rotate: number;
  split: boolean;
  selected: boolean;
}

export const original = (count: number): Sheet[] =>
  Array.from({ length: count }, (_, index) => ({
    page: index + 1,
    rotate: 0,
    split: false,
    selected: false,
  }));

/** A split belongs to the page before it. It cannot create an empty part at the end. */
function trim(sheets: Sheet[]): Sheet[] {
  const last = sheets.at(-1);
  return last?.split ? sheets.with(-1, { ...last, split: false }) : sheets;
}

export function arranged(order: number[], sheets: Sheet[]) {
  const pages = new Map(sheets.map((sheet) => [sheet.page, sheet]));
  return trim(order.flatMap((id) => pages.get(id) ?? []));
}

export function change(
  sheets: Sheet[],
  action: 'remove' | 'split' | 'select' | number,
  number?: number,
): Sheet[] {
  return trim(
    sheets.flatMap((sheet) => {
      if (number === undefined ? !sheet.selected : sheet.page !== number) return sheet;
      if (action === 'remove') return [];
      if (action === 'split') return { ...sheet, split: !sheet.split };
      if (action === 'select') return { ...sheet, selected: !sheet.selected };
      return { ...sheet, rotate: turnOf(sheet.rotate + action) };
    }),
  );
}

export function plan(sheets: Sheet[], total: number) {
  let doc = 0;
  let changed = total !== sheets.length;
  const operations = sheets.map(({ page, rotate }, index) => {
    if (sheets[index - 1]?.split) doc++;
    if (page !== index + 1 || rotate || doc) changed = true;
    return { page, rotate, doc };
  });
  return { operations, changed, parts: sheets.length ? doc + 1 : 0 };
}

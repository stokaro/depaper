/** The list with one entry at another place. */
export function moved(order: readonly number[], from: number, to: number): number[] {
  const next = [...order];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** The list with one entry directly before or after another one. */
export function movedBeside(
  order: readonly number[],
  id: number,
  other: number,
  side: 'before' | 'after',
): number[] {
  if (id === other) return [...order];
  const rest = order.filter((one) => one !== id);
  return rest.toSpliced(rest.indexOf(other) + (side === 'after' ? 1 : 0), 0, id);
}

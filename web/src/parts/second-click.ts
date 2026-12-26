/** Milliseconds between the two clicks of a double click. Windows and macOS have the same time. */
const time = 500;
/** Pixels. A hand moves a little between the two clicks. */
const reach = 12;

interface Place {
  x: number;
  y: number;
}

let last: (Place & { at: number }) | undefined;
/** A press here that is older than this time belongs to the click before it. */
let change: (Place & { until: number }) | undefined;
/** The click that is going on is ignored. */
let isIgnored = false;

function press({ clientX: x, clientY: y, timeStamp: at }: PointerEvent): void {
  isIgnored = !!change && at < change.until && Math.hypot(x - change.x, y - change.y) < reach;
  if (isIgnored) return;
  last = { x, y, at };
  change = undefined;
}

function pass(event: MouseEvent): void {
  if (event instanceof PointerEvent && event.type === 'pointerdown') press(event);
  // The keyboard and programs click without a press before it. Such a click has no number.
  if (!isIgnored || (event.type === 'click' && event.detail === 0)) return;
  event.preventDefault();
  event.stopImmediatePropagation();
}

for (const name of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'dblclick'] as const)
  addEventListener(name, pass, { capture: true });

/**
 * Call it when a click takes away what was under the pointer, for example when a dialog opens or closes. The
 * second click of a double click would hit what is there now, and nobody has meant that. So it does nothing.
 *
 * The times are the ones of the events. A busy page gets the second click late, but the click still knows when
 * it was made. One from before the change was on the screen cannot mean what is there now either.
 */
export function ignoreSecondClick(): void {
  if (!last) return;
  const own = { ...last, until: last.at + time };
  change = own;
  requestAnimationFrame(() => {
    own.until = Math.max(own.until, performance.now());
  });
}

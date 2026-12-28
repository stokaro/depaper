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
let isAtChange = false;

function press({ clientX: x, clientY: y, timeStamp: at }: PointerEvent): void {
  // Keep the browser's count only for a recent change. A later press stands on its own.
  isAtChange = !!change && at < change.until + 1500 && Math.hypot(x - change.x, y - change.y) < reach;
  isIgnored = !!change && isAtChange && at < change.until;
  if (isIgnored) return;
  last = { x, y, at };
  change = undefined;
}

function pass(event: MouseEvent): void {
  if (event instanceof PointerEvent && event.type === 'pointerdown') press(event);
  // With a slow redraw or a longer system interval, the browser can still count a double click.
  // Only the mouse event carries the count.
  if (event.type === 'mousedown' && isAtChange && event.detail > 1) isIgnored = true;
  // A keyboard click has no pointer. Firefox still gives Enter a click count of one.
  if (!isIgnored) return;
  if (event.type === 'click' && (event.detail === 0 || (event instanceof PointerEvent && !event.pointerType)))
    return;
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
export function ignoreSecondClick(interval = time): void {
  if (!last) return;
  const own = { ...last, until: last.at + interval };
  change = own;
  requestAnimationFrame(() => {
    own.until = Math.max(own.until, performance.now());
  });
}

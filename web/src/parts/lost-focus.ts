/** Milliseconds between two looks at the focus. */
const pause = 100;
/** A number of looks and not a time, because a busy page also comes to them late. */
const mostLooks = 20;

/**
 * Call it when a dialog or a menu goes away. It looks whether the focus is lost, because the control that has
 * opened it is gone by now, and then calls `onLost`.
 *
 * React Aria gives the focus back in the next frame, but a table does it only with its next rendering, which can
 * take long on a busy page. If something else has the focus by then, the table takes the first button of the
 * cell. So as long as the control is there, this waits.
 */
export function findLostFocus(opener: Element | null, onLost: () => void): void {
  const mayComeBack = () => opener !== document.body && opener?.isConnected;
  // After a click somewhere else, nothing may move the focus.
  const click = new AbortController();
  addEventListener('pointerdown', () => click.abort(), { capture: true, signal: click.signal });
  const look = (left: number) => {
    const isLost = !click.signal.aborted && document.activeElement === document.body;
    if (isLost && left > 0 && mayComeBack()) return void setTimeout(look, pause, left - 1);
    click.abort();
    if (isLost) onLost();
  };
  requestAnimationFrame(() => setTimeout(look, pause, mostLooks));
}

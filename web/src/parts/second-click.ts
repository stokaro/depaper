import styles from './second-click.module.css';

/** Milliseconds between the two clicks of a double click. Windows and macOS have the same time. */
const time = 500;
/** Milliseconds. After this time, the last click is not the reason for what happens now. */
const longAgo = 2000;

let last: { x: number; y: number; at: number } | undefined;
addEventListener(
  'pointerdown',
  ({ clientX: x, clientY: y, timeStamp: at }) => {
    last = { x, y, at };
  },
  { capture: true, passive: true },
);

/**
 * Call it when a click takes away what was under the pointer, for example when a dialog opens or closes. The
 * second click of a double click would hit what is there now, and nobody has meant that. So an invisible cover
 * takes it, and only at this place, for the time of a double click. The time begins when the change is on the
 * screen, because a busy page needs long for it, and the second click waits until then.
 */
export function coverSecondClick(): void {
  if (!last || performance.now() - last.at > longAgo) return;
  const cover = document.createElement('div');
  cover.className = styles.cover ?? '';
  cover.style.left = `${last.x}px`;
  cover.style.top = `${last.y}px`;
  // For React Aria, a click here is not a click beside the dialog, and it does not hide the cover.
  cover.dataset.reactAriaTopLayer = 'true';
  cover.setAttribute('aria-hidden', 'true');
  // The focus stays where it is.
  cover.addEventListener('mousedown', (event) => event.preventDefault());
  document.body.append(cover);
  requestAnimationFrame(() => setTimeout(() => cover.remove(), time));
}

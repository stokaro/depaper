import { hasMouse } from '../parts/media.ts';

/**
 * The part of the window that the keyboard on the screen of a phone leaves free (#519).
 *
 * Chrome and Firefox make the window smaller for the keyboard if a page asks for it. Safari cannot do that: the
 * keyboard covers the end of the page, for example the button that saves. There, `--visible-top`, `--visible-height`
 * and `--visible-end` have the place of the free part, and everything at the edge of the window follows them.
 */

/** Pixels. The bars of a browser that come and go are lower, and the lowest keyboard is higher. */
const lowestKeyboard = 100;

const isWritable = (element: Element | null): element is HTMLElement =>
  !!element?.matches('input:not([type=checkbox], [type=radio]), textarea, [contenteditable=true]');

/** Safari, and every browser on an iPhone, does not know the word and would write that to the console each time. */
function askForSmallerWindow(): void {
  if (navigator.vendor.startsWith('Apple')) return;
  const viewport = document.querySelector<HTMLMetaElement>('meta[name=viewport]');
  if (viewport) viewport.content += ', interactive-widget=resizes-content';
}

export function followVisibleArea(): void {
  askForSmallerWindow();
  const { visualViewport: area } = window;
  if (!area) return;
  const page = document.documentElement;
  let free = 0;
  const follow = () => {
    // Somebody who makes the page larger with two fingers sees a part of it, and the page stays as it is.
    const isEnlarged = area.scale > 1.01;
    const covered = page.clientHeight - area.height;
    const isCovered = !isEnlarged && covered > lowestKeyboard;
    const places = {
      '--visible-top': area.offsetTop,
      '--visible-height': area.height,
      '--visible-end': Math.max(covered - area.offsetTop, 0),
    };
    for (const [name, pixels] of Object.entries(places)) {
      if (isCovered) page.style.setProperty(name, `${pixels}px`);
      else page.style.removeProperty(name);
    }
    if (isEnlarged || area.height === free) return;
    // The browser has shown the field before the page got smaller. With a mouse, no keyboard comes: the user makes
    // the window lower, and may be reading something else than the field.
    const isSmaller = area.height < free;
    free = area.height;
    const field = document.activeElement;
    if (isSmaller && !hasMouse() && isWritable(field)) field.scrollIntoView({ block: 'nearest' });
  };
  follow();
  area.addEventListener('resize', follow);
  area.addEventListener('scroll', follow);
  // After a turn, the page can get its new size later than the visible part.
  window.addEventListener('resize', follow);
}

import { type FocusEvent, useLayoutEffect, useRef } from 'react';

/** The place that a screen reader and the keyboard go on from when nothing better is left. */
export function focusContent(): void {
  document.getElementById('content')?.focus();
}

/**
 * Properties for a list whose entries can be removed. When the control with the focus goes away, its neighbor
 * gets the focus. Otherwise the keyboard would start again at the top of the page.
 *
 * `places` says which controls can get it. An entry with other controls, such as the links in a text of
 * somebody else, needs one place for itself.
 */
export function useFocusStays(places = 'button, a[href], summary') {
  const area = useRef<HTMLElement>(null);
  const last = useRef<{ control: Element; index: number }>(undefined);
  const controls = (area: Element) => [...area.querySelectorAll<HTMLElement>(places)];
  const note = (control: Element) => {
    // The place of another control is the last one before it.
    const isUpTo = (place: Element) =>
      place === control || !!(place.compareDocumentPosition(control) & Node.DOCUMENT_POSITION_FOLLOWING);
    const isInside = area.current?.contains(control) && area.current !== control;
    const index = area.current && isInside ? controls(area.current).filter(isUpTo).length - 1 : -1;
    last.current = index < 0 ? undefined : { control, index };
  };

  useLayoutEffect(() => {
    const { activeElement } = document;
    if (activeElement && activeElement !== document.body) return note(activeElement);
    if (!last.current || !area.current || last.current.control.isConnected) return;
    const left = controls(area.current);
    (left[Math.min(last.current.index, left.length - 1)] ?? area.current).focus();
  });

  useLayoutEffect(
    () => () => {
      if (area.current?.contains(document.activeElement)) focusContent();
    },
    [],
  );

  return { ref: area, tabIndex: -1, onFocus: ({ target }: FocusEvent) => note(target) };
}

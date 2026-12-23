import { type FocusEvent, useLayoutEffect, useRef } from 'react';

const controls = (area: Element) => [...area.querySelectorAll<HTMLElement>('button, a[href], summary')];

/** The place that a screen reader and the keyboard go on from when nothing better is left. */
export function focusContent(): void {
  document.getElementById('content')?.focus();
}

/**
 * Properties for a list whose entries can be removed. When the control with the focus goes away, its neighbor
 * gets the focus. Otherwise the keyboard would start again at the top of the page.
 */
export function useFocusStays() {
  const area = useRef<HTMLElement>(null);
  const last = useRef<{ control: Element; index: number }>(undefined);
  const note = (control: Element) => {
    const index = area.current ? controls(area.current).indexOf(control as HTMLElement) : -1;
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

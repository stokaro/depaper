import { type RefObject, useEffect, useRef } from 'react';

/**
 * A step of a part can take the button with the focus away. Then the keyboard would start again at the top of the
 * page, so the part itself gets the focus. The next press of Tab is on its first control.
 */
export function useFocusOnStep(step: string): RefObject<HTMLElement | null> {
  const place = useRef<HTMLElement>(null);
  const before = useRef(step);
  useEffect(() => {
    if (before.current === step) return;
    before.current = step;
    const active = document.activeElement;
    if (!active || active === document.body || active === document.documentElement) place.current?.focus();
  }, [step]);
  return place;
}

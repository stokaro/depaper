import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { QueryField } from './query-field.tsx';

/** It stands on the page at once the next time. */
let arrived: typeof QueryField | undefined;

/**
 * The field that offers words needs more scripts than the page may load at its start. They come when the user opens
 * the menu with the modes, or with the page if it begins with a query. Until then, and if they do not come, the
 * plain field of the other modes takes the query. The new one never takes its place while the user types, so no
 * letter gets lost, also with an input method.
 */
export function useQueryField(isQuery: boolean, input: RefObject<HTMLInputElement | null>) {
  const [Field, setField] = useState(() => arrived);
  /** The user has typed into the plain field and has not left it. */
  const [isTyping, setTyping] = useState(false);
  const selection = useRef<[number | null, number | null, 'forward' | 'backward' | 'none']>(undefined);
  const load = useCallback(async () => {
    try {
      arrived ??= (await import('./query-field.tsx')).QueryField;
    } catch {
      // The query works without the words. The next look at the menu tries it again.
      return;
    }
    const field = input.current;
    if (field && field === document.activeElement)
      selection.current = [field.selectionStart, field.selectionEnd, field.selectionDirection ?? 'none'];
    setField(() => arrived);
  }, [input]);
  useEffect(() => {
    if (isQuery) void load();
  }, [isQuery, load]);

  const Shown = isQuery && !isTyping ? Field : undefined;
  useLayoutEffect(() => {
    if (Shown && selection.current) {
      input.current?.focus({ preventScroll: true });
      input.current?.setSelectionRange(...selection.current);
      selection.current = undefined;
    }
  }, [Shown, input]);
  return {
    Field: Shown,
    load,
    onType: () => setTyping(true),
    onLeave: () => {
      selection.current = undefined;
      setTyping(false);
    },
  };
}

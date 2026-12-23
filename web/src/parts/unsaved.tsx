import { useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { type BlockerFunction, useBlocker } from 'react-router';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';
import { isBelow } from './here.ts';

/** The paths of the forms with entries that the server does not have. */
const unsaved = new Set<{ path: string }>();

/**
 * Asks before entries get lost, whatever way the user leaves: a link, the back button, a reload or a closed
 * tab. `path` is the address of the form without its base path. The form stays in the page at this address
 * and at all below it, so nobody is asked there.
 *
 * A form that leaves by itself, for example after a save, calls the returned function right before. The
 * entries of all other forms stay protected.
 */
export function useUnsaved(isUnsaved: boolean, path: string): () => void {
  const own = useRef<{ path: string }>(undefined);
  const forget = useCallback(() => {
    if (own.current) unsaved.delete(own.current);
  }, []);
  useLayoutEffect(() => {
    if (!isUnsaved) return;
    own.current = { path };
    unsaved.add(own.current);
    return forget;
  }, [isUnsaved, path, forget]);
  return forget;
}

/** For the end of the whole interface, when it loads again for another user. */
export const forgetUnsaved = (): void => unsaved.clear();

/** The question itself. The frame has it once for all forms. */
export function UnsavedQuestion() {
  const { text } = useLanguage();
  const wouldLose = useCallback<BlockerFunction>(
    ({ nextLocation }) => [...unsaved].some(({ path }) => !isBelow(nextLocation.pathname, path)),
    [],
  );
  const { state, proceed, reset } = useBlocker(wouldLose);

  useEffect(() => {
    const ask = (event: BeforeUnloadEvent) => {
      if (unsaved.size > 0) event.preventDefault();
    };
    window.addEventListener('beforeunload', ask);
    return () => window.removeEventListener('beforeunload', ask);
  }, []);

  return (
    <Dialog
      isAlert
      title={text('unsaved-title')}
      isOpen={state === 'blocked'}
      onClose={() => reset?.()}
      actions={
        <>
          <ActionButton main onPress={() => reset?.()}>
            {text('unsaved-stay')}
          </ActionButton>
          <ActionButton onPress={() => proceed?.()}>{text('unsaved-leave')}</ActionButton>
        </>
      }
    >
      <p>{text('unsaved-reason')}</p>
    </Dialog>
  );
}

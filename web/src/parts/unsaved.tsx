import { useCallback, useEffect, useLayoutEffect } from 'react';
import { type BlockerFunction, useBlocker } from 'react-router';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';

/** The paths of the forms with entries that the server does not have. */
const unsaved = new Set<{ path: string }>();

/**
 * Asks before entries get lost, whatever way the user leaves: a link, the back button, a reload or a closed
 * tab. `path` is the address of the form without its base path. The form stays in the page at this address
 * and at all below it, so nobody is asked there.
 */
export function useUnsaved(isUnsaved: boolean, path: string): void {
  useLayoutEffect(() => {
    if (!isUnsaved) return;
    const own = { path };
    unsaved.add(own);
    return () => void unsaved.delete(own);
  }, [isUnsaved, path]);
}

/** For a page that leaves by itself, for example after a save. It must call this right before. */
export const forgetUnsaved = (): void => unsaved.clear();

const isBelow = (address: string, path: string) => address === path || address.startsWith(`${path}/`);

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

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { type BlockerFunction, type Location, useBlocker } from 'react-router';
import { basePath } from '../address.ts';
import type { Translate } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';
import { isBelow } from './here.ts';

/** Something with a question of its own, for example a changed view. */
export interface Leaving {
  /** In the language of the moment, because the question can be open while it changes. */
  title: (text: Translate) => string;
  reason: (text: Translate) => string;
  /** Whether nothing gets lost on the way to this address. */
  isKept: (to: Location) => boolean;
  /** Tells whether it has worked. It is missing if the user may not save. */
  save?: (() => Promise<boolean>) | undefined;
  /** Runs when the user leaves without saving. A form goes with its page, and other entries need this. */
  drop?: () => void;
}

export interface Unsaved {
  isDocument?: boolean;
  path: string;
  leaving?: { current: Leaving | undefined };
}

/** The forms with entries that the server does not have. */
const unsaved = new Set<Unsaved>();
export const hasUnsaved = () => unsaved.size > 0;
export const hasOtherEntries = () => [...unsaved].some((one) => !one.isDocument);

/**
 * Asks before entries get lost, whatever way the user leaves: a link, the back button, a reload or a closed
 * tab. `path` is the address of the form without its base path. The form stays in the page at this address
 * and at all below it, so nobody is asked there.
 *
 * A form that leaves by itself, for example after a save, calls the returned function right before. The
 * entries of all other forms stay protected.
 */
export function useUnsaved(isUnsaved: boolean, path: string, leaving?: Leaving): () => void {
  const own = useRef<Unsaved>(undefined);
  /** The state at the last render. A question can come long after the form has begun to wait. */
  const latest = useRef(leaving);
  useLayoutEffect(() => {
    latest.current = leaving;
  });
  const forget = useCallback(() => {
    if (own.current) unsaved.delete(own.current);
  }, []);
  useLayoutEffect(() => {
    if (!isUnsaved) return;
    own.current = { path, leaving: latest };
    unsaved.add(own.current);
    return forget;
  }, [isUnsaved, path, forget]);
  return forget;
}

/** The same for entries that belong to no page, such as the ones of an open document. */
export function protect(entries: Unsaved): () => void {
  unsaved.add(entries);
  return () => unsaved.delete(entries);
}

/** For the end of the whole interface, when it loads again for another user. */
export const forgetUnsaved = (): void => unsaved.clear();

/** What gets lost on the way to this address. */
const lostAt = (to: Location): Unsaved[] =>
  [...unsaved].filter(({ path, leaving }) => !isBelow(to.pathname, path) && !leaving?.current?.isKept(to));

/** The question itself. The frame has it once for all forms. */
export function UnsavedQuestion() {
  const { text } = useLanguage();
  const wouldLose = useCallback<BlockerFunction>(({ nextLocation }) => lostAt(nextLocation).length > 0, []);
  const { state, location, proceed, reset } = useBlocker(wouldLose);
  const [isSaving, setSaving] = useState(false);
  // The blocker receives a route. The pending location still includes the installation path.
  const pathname = location?.pathname;
  const lost =
    location && pathname?.startsWith(basePath)
      ? lostAt({ ...location, pathname: pathname.slice(basePath.length - 1) })
      : location
        ? lostAt(location)
        : [];
  // Only one thing at a time has words of its own. For several, the common ones are right.
  const own = lost.length === 1 ? lost[0]?.leaving?.current : undefined;
  const saveAndLeave = async (save: () => Promise<boolean>) => {
    setSaving(true);
    const isSaved = await save();
    setSaving(false);
    // The page says why it has failed.
    if (isSaved) proceed?.();
    else reset?.();
  };

  const leave = () => {
    for (const { leaving } of lost) leaving?.current?.drop?.();
    proceed?.();
  };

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
      title={own ? own.title(text) : text('unsaved-title')}
      isOpen={state === 'blocked'}
      onClose={isSaving ? undefined : () => reset?.()}
      actions={
        <>
          <ActionButton main isDisabled={isSaving} onPress={() => reset?.()}>
            {text('unsaved-stay')}
          </ActionButton>
          {own?.save && (
            <ActionButton isDisabled={isSaving} onPress={() => own.save && saveAndLeave(own.save)}>
              {text(isSaving ? 'saving' : 'unsaved-save')}
            </ActionButton>
          )}
          <ActionButton isDisabled={isSaving} onPress={leave}>
            {text('unsaved-leave')}
          </ActionButton>
        </>
      }
    >
      <p>{own ? own.reason(text) : text('unsaved-reason')}</p>
    </Dialog>
  );
}

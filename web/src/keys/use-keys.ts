import { useContext, useEffectEvent, useLayoutEffect, useRef } from 'react';
import { useHref, useLocation } from 'react-router';
import { RouterContext } from '../parts/here.ts';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  belongsToField,
  isBetweenFields,
  isCovered,
  isField,
  isSingle,
  type KeyAction,
  KeyRegistry,
  keyOf,
  TextFlow,
} from './registry.ts';

export const isMac = /^(?:Mac|iP)/.test(navigator.platform);

export const registry = new KeyRegistry();
const text = new TextFlow();

type Given = KeyAction | false | undefined;

function useGroup(place: 'page' | 'everywhere', name: string, actions: readonly Given[]) {
  const group = { name, actions: actions.filter((action) => !!action) };
  const latest = useRef(group);
  useLayoutEffect(() => {
    latest.current = group;
  });
  useLayoutEffect(() => registry.add(place, () => latest.current), [place]);
}

/**
 * Keys that work while this part is in the page. The list of keys names them under `name`. Leave out a key
 * that the user has no right for. A key without a right moment, such as the next page on the last one, stays.
 */
export const useKeys = (name: string, actions: readonly Given[]): void => useGroup('page', name, actions);

/** The keys of the frame. Exactly one part calls this, and it also listens for all others. */
export function useKeysEverywhere(name: string, actions: readonly Given[]): void {
  useGroup('everywhere', name, actions);
  const { direction } = useLanguage();
  const hasSingles = usePreference('depaper.single_keys');
  const router = useContext(RouterContext);
  const pathname = useHref(useLocation().pathname);
  /** The page in the window goes away in a moment. Its keys must not do anything to the next one. */
  const isLeaving = () => {
    const next = router && (router.state.navigation.location ?? router.state.location);
    return !!next && next.pathname !== pathname;
  };
  const press = useEffectEvent((event: KeyboardEvent) => {
    if (event.isComposing || event.defaultPrevented) return;
    if (text.takes(event, isField(event.target) || isBetweenFields(event.target) || isLeaving())) return;
    const key = keyOf(event, { isMac, isMirrored: direction === 'rtl' });
    if (!key || (isSingle(key) && !hasSingles)) return;
    if (belongsToField(key, event.target) || isCovered(key)) return;
    const action = registry.find(key, isLeaving() ? ['everywhere'] : undefined);
    if (!action) return;
    // Otherwise a letter would also move the focus in a list, and Ctrl+S would save the page as a file.
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) action.run();
  });
  // Before the browser draws: who sees the page can use its keys.
  useLayoutEffect(() => {
    const listen = (event: KeyboardEvent) => press(event);
    window.addEventListener('keydown', listen, true);
    return () => window.removeEventListener('keydown', listen, true);
  }, []);
}

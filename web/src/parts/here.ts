import { createContext, useCallback, useContext, useEffect, useRef } from 'react';
import { type createBrowserRouter, useHref, useNavigation } from 'react-router';

/** Whether an address belongs to the page at `path`, or to a part of this page. */
export const isBelow = (address: string, path: string): boolean =>
  address === path || address.startsWith(`${path}/`);

/** Whether the user is on the way from the page at `path` to another one, which still loads. */
export function useIsLeaving(path: string, hasSections: boolean): boolean {
  const { location } = useNavigation();
  // The address of a navigation has the base path.
  const own = useHref(path);
  if (!location) return false;
  return hasSections ? !isBelow(location.pathname, own) : location.pathname !== own;
}

/** The router knows at once where the user goes. The hooks of React Router know it when React has drawn it. */
export const RouterContext = createContext<ReturnType<typeof createBrowserRouter> | undefined>(undefined);

/**
 * Tells whether the page at `path` is still open and the user is not on the way to another one. Everything
 * that opens another page or takes a question away after an answer of the server must ask this first: the
 * answer can come late, and the user can already type somewhere else. `hasSections` is for a page with more
 * addresses below its own one.
 */
export function useIsHere(path: string, hasSections: boolean): () => boolean {
  const router = useContext(RouterContext);
  const own = useHref(path);
  const isOpen = useRef(false);
  useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);
  return useCallback(() => {
    if (!router) throw new Error('This part needs RouterContext');
    const { pathname } = router.state.navigation.location ?? router.state.location;
    return isOpen.current && (hasSections ? isBelow(pathname, own) : pathname === own);
  }, [router, own, hasSections]);
}

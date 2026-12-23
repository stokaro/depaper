import { type RefObject, useEffect, useRef } from 'react';
import { useHref, useNavigation } from 'react-router';

/** Whether an address belongs to the page at `path`, or to a part of this page. */
export const isBelow = (address: string, path: string): boolean =>
  address === path || address.startsWith(`${path}/`);

/**
 * True while the page at `path` is open and the user is not on the way to another one. Everything that opens
 * another page or takes a question away after an answer of the server must look here first: the answer can
 * come late, and the user can already type somewhere else. `hasSections` is for a page with more addresses
 * below its own one.
 */
export function useIsHere(path: string, hasSections: boolean): RefObject<boolean> {
  const { location } = useNavigation();
  // The address of a navigation has the base path.
  const own = useHref(path);
  const isOwn = (address: string) => (hasSections ? isBelow(address, own) : address === own);
  const isLeaving = !!location && !isOwn(location.pathname);
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = !isLeaving;
    return () => {
      isHere.current = false;
    };
  }, [isLeaving]);
  return isHere;
}

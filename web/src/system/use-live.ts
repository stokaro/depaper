import { useCallback, useSyncExternalStore } from 'react';
import { useApp } from '../start/app.tsx';

/** Whether the live connection of this page is open. */
export function useIsLive(): boolean {
  const { live } = useApp();
  const subscribe = useCallback((listener: () => void) => live.listen({ onChange: listener }), [live]);
  return useSyncExternalStore(subscribe, () => live.isOpen);
}

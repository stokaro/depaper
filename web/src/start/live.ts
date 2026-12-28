import { pageAddress } from '../address.ts';
import { LiveConnection, type LiveMessage } from '../api/live.ts';
import { subscribeToServer } from '../api/server-state.ts';

export interface LiveListener {
  onMessage?: (message: LiveMessage) => void;
  /** Messages come from now on, or they do not come any more. What happened between, no message tells. */
  onChange?: (isOpen: boolean) => void;
}

/** The connection that brings the messages of the server to all parts of the page. */
export interface Live {
  readonly isOpen: boolean;
  send: (message: LiveMessage) => void;
  renew: () => void;
  /** The result ends it. */
  listen: (listener: LiveListener) => () => void;
}

/** Keeps the connection as long as the page is open and the user has a session. */
export function startLive(): Live {
  const listeners = new Set<LiveListener>();
  const connection = new LiveConnection({
    open: () =>
      new WebSocket(`${location.origin.replace(/^http/, 'ws')}${pageAddress('ws/status/')}?imports=1`),
    onMessage: (message) => {
      for (const { onMessage } of listeners) onMessage?.(message);
    },
    onChange: (isOpen) => {
      for (const { onChange } of listeners) onChange?.(isOpen);
    },
  });
  connection.start();
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) connection.check();
  });
  window.addEventListener('online', () => connection.renew());
  subscribeToServer((state) => {
    if (state === 'ready') connection.start();
    else connection.stop();
  });
  return {
    send: (message) => connection.send(message),
    renew: () => connection.renew(),
    get isOpen() {
      return connection.isOpen;
    },
    listen: (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

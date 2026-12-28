import type { IncomingMessage } from 'node:http';
import type { Duplex } from 'node:stream';
import { WebSocketServer } from 'ws';

/** Calls `send` for each message to the user of these cookies, until somebody calls the result. */
export type Listen = (
  cookies: string,
  send: (message: object) => void,
  panel: boolean,
  lookup: (read: (ids: string[]) => void) => void,
) => () => void;

/** The part of a server that is used here. The one of Vite can speak HTTP/2 too. */
interface Server {
  on: (event: 'upgrade', open: (request: IncomingMessage, socket: Duplex, head: Buffer) => void) => unknown;
}

/** Opens the live connection at this path, see docs/live-connection.md. */
export function addLiveConnection(server: Server, path: string, listen: Listen): void {
  const sockets = new WebSocketServer({ noServer: true });
  server.on('upgrade', (request, stream, head) => {
    // Vite has a connection of its own for the changes in the code.
    const panel = request.url === `${path}?imports=1`;
    if (!panel && request.url !== path) return;
    sockets.handleUpgrade(request, stream, head, (socket) => {
      const send = (message: object) => socket.send(JSON.stringify(message));
      const stop = listen(request.headers.cookie ?? '', send, panel, (read) => {
        socket.on('message', (input) => {
          let message: { type?: string; data?: unknown } | null;
          try {
            message = JSON.parse(input.toString());
          } catch {
            return;
          }
          if (message?.type !== 'import_lookup') return;
          const ids = message.data;
          if (!Array.isArray(ids) || !ids.length || ids.length > 50) return;
          if (ids.every((id) => typeof id === 'string' && /^[a-zA-Z0-9-]{1,64}$/.test(id))) read(ids);
        });
      });
      send({ type: 'heartbeat' });
      const signOfLife = setInterval(() => send({ type: 'heartbeat' }), 30_000);
      socket.on('error', () => {});
      socket.on('close', () => {
        clearInterval(signOfLife);
        stop();
      });
    });
  });
}

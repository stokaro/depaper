import type { IncomingMessage } from 'node:http';
import type { Duplex } from 'node:stream';
import { WebSocketServer } from 'ws';

/** Calls `send` for each message to the user of these cookies, until somebody calls the result. */
export type Listen = (cookies: string, send: (message: object) => void) => () => void;

/** The part of a server that is used here. The one of Vite can speak HTTP/2 too. */
interface Server {
  on: (event: 'upgrade', open: (request: IncomingMessage, socket: Duplex, head: Buffer) => void) => unknown;
}

/** Opens the live connection at this path, see docs/live-connection.md. */
export function addLiveConnection(server: Server, path: string, listen: Listen): void {
  const sockets = new WebSocketServer({ noServer: true });
  server.on('upgrade', (request, stream, head) => {
    // Vite has a connection of its own for the changes in the code.
    if (request.url !== path) return;
    sockets.handleUpgrade(request, stream, head, (socket) => {
      const send = (message: object) => socket.send(JSON.stringify(message));
      send({ type: 'heartbeat' });
      const signOfLife = setInterval(() => send({ type: 'heartbeat' }), 30_000);
      const stop = listen(request.headers.cookie ?? '', send);
      socket.on('error', () => {});
      socket.on('close', () => {
        clearInterval(signOfLife);
        stop();
      });
    });
  });
}

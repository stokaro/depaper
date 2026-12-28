import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { LiveConnection, type Socket } from './live.ts';

let sockets: (Socket & { isClosed: boolean })[];
let changes: boolean[];
let messages: string[];
let live: LiveConnection;

const last = () => {
  const socket = sockets.at(-1);
  if (!socket) throw new Error('no connection');
  return socket;
};
const say = (type: string, socket = last()) =>
  socket.onmessage?.call({} as WebSocket, { data: JSON.stringify({ type }) } as MessageEvent);
const close = (socket = last()) => socket.onclose?.call({} as WebSocket, {} as CloseEvent);
const seconds = (count: number) => vi.advanceTimersByTime(count * 1000);

beforeEach(() => {
  vi.useFakeTimers();
  sockets = [];
  changes = [];
  messages = [];
  live = new LiveConnection({
    open: () => {
      const socket: (typeof sockets)[number] = {
        isClosed: false,
        send: vi.fn(),
        onclose: null,
        onmessage: null,
        close: () => {
          socket.isClosed = true;
        },
      };
      sockets.push(socket);
      return socket;
    },
    onMessage: ({ type }) => messages.push(type),
    onChange: (isOpen) => changes.push(isOpen),
  });
});

afterEach(() => {
  live.stop();
  vi.useRealTimers();
});

test('counts as open after the first message', () => {
  live.start();
  expect(live.isOpen).toBe(false);
  say('heartbeat');
  expect(live.isOpen).toBe(true);
  say('status_update');
  expect(changes).toEqual([true]);
  expect(messages).toEqual(['heartbeat', 'status_update']);
});

test('tries again with growing pauses, and never gives up', () => {
  live.start();
  for (const pause of [1, 2, 4, 8, 15, 30, 60, 60, 60]) {
    const count = sockets.length;
    close();
    seconds(pause - 0.1);
    expect(sockets).toHaveLength(count);
    seconds(0.1);
    expect(sockets).toHaveLength(count + 1);
  }
  expect(changes).toEqual([]);
});

test('begins with a short pause after a connection that has worked', () => {
  live.start();
  for (let attempt = 0; attempt < 6; attempt += 1) {
    close();
    seconds(60);
  }
  say('heartbeat');
  seconds(30);
  say('heartbeat');
  seconds(31);
  close();
  expect(changes).toEqual([true, false]);
  const count = sockets.length;
  seconds(1);
  expect(sockets).toHaveLength(count + 1);
});

test('a proxy that closes each connection at once does not get one every second', () => {
  live.start();
  for (let attempt = 0; attempt < 5; attempt += 1) {
    say('heartbeat');
    close();
    seconds(15);
  }
  const count = sockets.length;
  say('heartbeat');
  close();
  seconds(29);
  expect(sockets).toHaveLength(count);
});

test('leaves a connection that is silent', () => {
  live.start();
  say('heartbeat');
  seconds(74);
  expect(live.isOpen).toBe(true);
  seconds(1);
  expect(live.isOpen).toBe(false);
  expect(sockets[0]?.isClosed).toBe(true);
  seconds(1);
  expect(sockets).toHaveLength(2);
  // The old one has nothing to say any more.
  expect(sockets[0]?.onmessage).toBeNull();
});

test('a page that comes back does not wait', () => {
  live.start();
  say('heartbeat');
  // The computer sleeps, and its timers stand still.
  vi.setSystemTime(Date.now() + 3_600_000);
  live.check();
  expect(live.isOpen).toBe(false);
  live.check();
  expect(sockets).toHaveLength(2);
});

test('a new network gets a new connection at once', () => {
  live.start();
  say('heartbeat');
  live.renew();
  expect(sockets).toHaveLength(2);
  expect(sockets[0]?.isClosed).toBe(true);
  say('heartbeat');
  expect(changes).toEqual([true, false, true]);
  // The end of the old one does not end the new one.
  seconds(60);
  expect(live.isOpen).toBe(true);
});

test('stays closed without a session', () => {
  live.start();
  say('heartbeat');
  live.stop();
  expect(changes).toEqual([true, false]);
  seconds(300);
  live.check();
  live.renew();
  expect(sockets).toHaveLength(1);
  live.start();
  expect(sockets).toHaveLength(2);
});

import { type AddressInfo, connect, createServer, type Socket } from 'node:net';

/** Stands between the browser and the server at this address, and breaks the connection at an exact moment. */
export async function startRelay(base: string) {
  const { hostname, port, pathname } = new URL(base);
  const sockets = new Set<Socket>();
  let isBroken = false;
  let isMute = false;
  let received = 0;
  let steps: { after: number; step: () => void }[] = [];

  const breakOff = () => {
    isBroken = true;
    for (const socket of sockets) socket.destroy();
  };
  const server = createServer((browser) => {
    if (isBroken) return browser.destroy();
    const target = connect(Number(port), '127.0.0.1');
    for (const [socket, other] of [
      [browser, target],
      [target, browser],
    ] as const) {
      sockets.add(socket);
      // A broken connection is what the test wants.
      socket.on('error', () => {});
      socket.on('close', () => {
        sockets.delete(socket);
        other.destroy();
      });
    }
    browser.on('data', (data) => {
      received += data.length;
      if (!target.write(data)) {
        browser.pause();
        target.once('drain', () => browser.resume());
      }
      for (const { step } of steps.filter(({ after }) => received > after)) step();
      steps = steps.filter(({ after }) => received <= after);
    });
    target.on('data', (data) => isMute || browser.write(data));
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));

  return {
    address: `http://${hostname}:${(server.address() as AddressInfo).port}${pathname}`,
    /** Breaks the connection when the browser has sent so many more bytes. */
    breakAfter(bytes: number) {
      steps.push({ after: received + bytes, step: breakOff });
    },
    /**
     * The browser gets no answer after it has sent so many more bytes, but the
     * server still gets everything. The result comes at this moment.
     */
    muteAfter(bytes: number): Promise<void> {
      return new Promise((resolve) => {
        const step = () => {
          isMute = true;
          resolve();
        };
        steps.push({ after: received + bytes, step });
      });
    },
    breakOff,
    repair() {
      isBroken = false;
      isMute = false;
    },
    close() {
      breakOff();
      server.close();
    },
  };
}

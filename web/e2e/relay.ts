import { type AddressInfo, connect, createServer, type Socket } from 'node:net';

const endOfForm = Buffer.from('--\r\n');

/** Stands between the browser and the server at this address, and breaks the connection at an exact moment. */
export async function startRelay(base: string) {
  const { hostname, port, pathname } = new URL(base);
  const sockets = new Set<Socket>();
  const browsers = new Set<Socket>();
  let isBroken = false;
  let isMute = false;
  let lossAfterEnd: number | undefined;
  let received = 0;
  let steps: { after: number; step: () => void }[] = [];

  const breakOff = () => {
    isBroken = true;
    for (const socket of sockets) socket.destroy();
  };
  const loseBrowser = () => {
    isBroken = true;
    for (const socket of browsers) socket.destroy();
  };
  const server = createServer((browser) => {
    if (isBroken) return browser.destroy();
    const target = connect(Number(port), '127.0.0.1');
    browsers.add(browser);
    browser.on('close', () => browsers.delete(browser));
    for (const [socket, other] of [
      [browser, target],
      [target, browser],
    ] as const) {
      sockets.add(socket);
      // A broken connection is what the test wants.
      socket.on('error', () => {});
      socket.on('close', () => {
        sockets.delete(socket);
        // The other side still gets what has arrived here.
        other.destroySoon();
      });
    }
    browser.on('data', (data) => {
      received += data.length;
      if (!target.write(data)) {
        browser.pause();
        target.once('drain', () => browser.resume());
      }
      if (lossAfterEnd !== undefined && data.subarray(-4).equals(endOfForm)) {
        if (lossAfterEnd) setTimeout(loseBrowser, lossAfterEnd);
        else loseBrowser();
        lossAfterEnd = undefined;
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
    /**
     * Breaks the connection to the browser at the last byte of the next upload,
     * or so many milliseconds later. The server has the whole file.
     */
    breakAtNextEnd(milliseconds = 0) {
      lossAfterEnd = milliseconds;
    },
    /** The browser loses the connection after so many more bytes, at the moment of the result. The server still gets them. */
    loseBrowserAfter(bytes: number): Promise<void> {
      return new Promise((resolve) => {
        const step = () => {
          loseBrowser();
          resolve();
        };
        steps.push({ after: received + bytes, step });
      });
    },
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

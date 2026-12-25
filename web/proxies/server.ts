import { execFile } from 'node:child_process';
import { setTimeout } from 'node:timers/promises';
import { promisify } from 'node:util';

/** A server that the tests may kill. It has a limit for the size of an upload. */
export const limited = 'http://localhost:9482';

const compose = (...command: string[]) =>
  promisify(execFile)('docker', ['compose', '--file', '../dev/proxies/compose.yaml', ...command]);

/** A server without an account that sends its mail to `mailbox`. */
export const empty = 'http://localhost:9483';

/** The API of Mailpit, which catches the mail. */
export const mailbox = 'http://localhost:9484/api/v1';

/**
 * The server gets no time to end its work, as after a power failure.
 *
 * Compose looks into a list of Docker before it starts a server, and does nothing if the server runs there. After a
 * stop, the list can be late. So this waits until the list has the end too.
 */
export const kill = async () => {
  const limit = 30_000;
  await compose('kill', 'depaper-limited');
  const end = Date.now() + limit;
  while ((await compose('ps', '--quiet', '--status', 'running', 'depaper-limited')).stdout.trim()) {
    if (Date.now() > end)
      throw new Error(`Docker still lists the server as running ${limit / 1000} seconds after its end`);
    await setTimeout(100);
  }
};

const up = (...rest: string[]) => compose('up', '--detach', '--no-build', '--no-deps', '--wait', ...rest);

/** Starts it again with the same data, and waits until it answers. */
export const start = () => up('depaper-limited');

/** Starts the server without an account anew. Its data is in memory, so all accounts are gone. */
export const startEmpty = () => up('--force-recreate', 'depaper-new');

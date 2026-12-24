import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

/** A server that the tests may kill. It has a limit for the size of an upload. */
export const limited = 'http://localhost:9482';

const compose = (...command: string[]) =>
  promisify(execFile)('docker', ['compose', '--file', '../dev/proxies/compose.yaml', ...command]);

/** A server without an account that sends its mail to `mailbox`. */
export const empty = 'http://localhost:9483';

/** The API of Mailpit, which catches the mail. */
export const mailbox = 'http://localhost:9484/api/v1';

/** The server gets no time to end its work, as after a power failure. */
export const kill = () => compose('kill', 'depaper-limited');

const up = (...rest: string[]) => compose('up', '--detach', '--no-build', '--no-deps', '--wait', ...rest);

/** Starts it again with the same data, and waits until it answers. */
export const start = () => up('depaper-limited');

/** Starts the server without an account anew. Its data is in memory, so all accounts are gone. */
export const startEmpty = () => up('--force-recreate', 'depaper-new');

import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

/** A server that the tests may kill. It has a limit for the size of an upload. */
export const limited = 'http://localhost:9482';

const compose = (...command: string[]) =>
  promisify(execFile)('docker', ['compose', '--file', '../dev/proxies/compose.yaml', ...command]);

/** The server gets no time to end its work, as after a power failure. */
export const kill = () => compose('kill', 'depaper-limited');

/** Starts it again with the same data, and waits until it answers. */
export const start = () => compose('up', '--detach', '--no-build', '--no-deps', '--wait', 'depaper-limited');

import type { components } from '../api/schema.ts';
import type { MessageId } from '../text/catalog.ts';

type Schemas = components['schemas'];
export type SystemStatus = Schemas['SystemStatus'];
export type State = Schemas['SystemState'];

/** The regular jobs that a superuser can start from here. */
export type Job = 'train_classifier' | 'sanity_check';

/** One line of the dialog. */
export interface Part {
  name: Extract<MessageId, `part-${string}`>;
  state: State;
  /** The sentence of the server. A good state has none. */
  reason?: string | null;
  /** The last run, or the last change. */
  time?: string | null;
  job?: Job;
  space?: { total: number; free: number };
}

const folders = {
  data: 'part-data',
  media: 'part-media',
  scratch: 'part-scratch',
  consumption: 'part-consumption',
} as const satisfies Record<string, Part['name']>;

const isFolder = (name: string): name is keyof typeof folders => Object.hasOwn(folders, name);

const databasePart = ({ database }: SystemStatus): Part => ({
  name: 'part-database',
  state: database.status,
  reason: database.error,
});

function taskParts({ tasks, depaper: { imports } }: SystemStatus): Part[] {
  return [
    { name: 'part-queue', state: tasks.celery_status, reason: tasks.celery_error },
    { name: 'part-imports', state: imports.status, reason: imports.error },
  ];
}

function healthParts({ tasks, depaper: { mail } }: SystemStatus, isLive: boolean): Part[] {
  return [
    {
      name: 'part-index',
      state: tasks.index_status,
      reason: tasks.index_error,
      time: tasks.index_last_modified,
    },
    {
      name: 'part-training',
      state: tasks.classifier_status,
      reason: tasks.classifier_error,
      time: tasks.classifier_last_trained,
      job: 'train_classifier',
    },
    {
      name: 'part-file-check',
      state: tasks.sanity_check_status,
      reason: tasks.sanity_check_error,
      time: tasks.sanity_check_last_run,
      job: 'sanity_check',
    },
    { name: 'part-mail', state: mail.status, reason: mail.error, time: mail.last_run },
    // Only this browser knows it. Without the connection, the pages ask every few seconds.
    { name: 'part-live', state: isLive ? 'OK' : 'WARNING' },
  ];
}

function folderParts({ depaper }: SystemStatus): Part[] {
  const known = depaper.folders.flatMap(({ name, status: state, error: reason, total, available }) => {
    if (!isFolder(name)) return [];
    const hasSpace = name !== 'consumption' && total !== null && available !== null;
    const space = hasSpace ? { space: { total, free: available } } : {};
    return [{ name: folders[name], state, reason, ...space }];
  });
  // The sentence names the program.
  const programs = depaper.programs.map(({ status: state, error: reason }) => ({
    name: 'part-program' as const,
    state,
    reason,
  }));
  return [...known, ...programs];
}

/** All lines in their groups. */
export const groupsOf = (status: SystemStatus, isLive: boolean) => ({
  health: healthParts(status, isLive),
  folders: folderParts(status),
  tasks: taskParts(status),
  database: [databasePart(status)],
});

/** The worst state of all lines, for the mark on the button. */
export function worstOf(status: SystemStatus, isLive: boolean): 'OK' | 'WARNING' | 'ERROR' {
  const states = Object.values(groupsOf(status, isLive)).flatMap((parts) => parts.map(({ state }) => state));
  return (['ERROR', 'WARNING'] as const).find((state) => states.includes(state)) ?? 'OK';
}

/** For an error report. Everything of the server, and what only this browser knows. */
export const reportOf = (status: SystemStatus, isLive: boolean): string =>
  JSON.stringify({ ...status, live_connection: isLive ? 'OK' : 'WARNING' }, null, 2);

/** The state of the synthetic server. It is new, and one folder has little space. */

import type { components } from '../src/api/schema.ts';

type Schemas = components['schemas'];

const good = { status: 'OK', error: null } as const;
const giga = 2 ** 30;

export function systemStatus(): Schemas['SystemStatus'] {
  return {
    pngx_version: '3.6.3',
    depaper_version: '0.1.0',
    server_os: 'Linux-6.12.0-x86_64',
    install_type: 'docker',
    storage: { total: 500 * giga, available: 320 * giga },
    database: {
      type: 'postgresql',
      url: 'paperless',
      ...good,
      migration_status: { latest_migration: '0000000017_add_character_count', unapplied_migrations: [] },
    },
    tasks: {
      redis_url: '',
      redis_status: 'OK',
      redis_error: null,
      celery_url: '',
      celery_status: 'OK',
      celery_error: null,
      index_status: 'OK',
      index_last_modified: new Date(Date.now() - 300_000).toISOString(),
      index_error: null,
      classifier_status: 'WARNING',
      classifier_last_trained: null,
      classifier_error: 'Depaper has not learned from the documents yet.',
      sanity_check_status: 'WARNING',
      sanity_check_last_run: null,
      sanity_check_error: 'The files have not been checked yet.',
      llmindex_status: 'DISABLED',
      llmindex_last_modified: null,
      llmindex_error: 'This server has no AI index.',
      summary: { days: 30, total_count: 1240, pending_count: 3, success_count: 1229, failure_count: 8 },
    },
    depaper: {
      mail: { ...good, last_run: new Date(Date.now() - 240_000).toISOString() },
      imports: { ...good, waiting: 3, waiting_since: new Date(Date.now() - 60_000).toISOString() },
      folders: [
        { name: 'data', ...good, total: 100 * giga, available: 40 * giga },
        { name: 'media', ...good, total: 500 * giga, available: 320 * giga },
        {
          name: 'scratch',
          status: 'WARNING',
          error: 'Only 1200 MB are free.',
          total: 8 * giga,
          available: 1.2 * giga,
        },
        { name: 'consumption', ...good, total: 500 * giga, available: 320 * giga },
      ],
      programs: [],
    },
  };
}

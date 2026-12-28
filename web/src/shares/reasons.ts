import type { PlainMessageId } from '../text/catalog.ts';
import type { Bundle } from './requests.ts';

/** Why a visitor gets nothing, by the state of the link. An ended link says so itself. */
export const whyStopped: Partial<Record<string, PlainMessageId>> = {
  creator_without_right: 'share-stopped-creator',
  file_missing: 'share-stopped-file',
};

/** The work of the server on a ZIP file. */
export const bundleStates = {
  pending: 'bundle-pending',
  processing: 'bundle-processing',
  ready: 'bundle-ready',
  failed: 'bundle-failed',
} as const satisfies Record<string, PlainMessageId>;

/** What the server says about a failure is in English. */
const failures: Partial<Record<string, PlainMessageId>> = {
  FileMissing: 'bundle-file-missing',
  Interrupted: 'bundle-interrupted',
  NoDocuments: 'bundle-no-documents',
  PermissionDenied: 'bundle-no-right',
  QuarantinedBundle: 'bundle-quarantined',
  StorageFull: 'bundle-disk-full',
};

export const whyFailed = ({ last_error: error }: Pick<Bundle, 'last_error'>): PlainMessageId =>
  failures[error?.exception_type ?? ''] ?? 'bundle-failed-help';

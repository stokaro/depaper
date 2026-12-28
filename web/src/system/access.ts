import type { Myself } from '../api/client.ts';
import { may } from '../pages/table.ts';

/** Superusers have all rights. Staff and whoever may watch the system can read its state too. */
export const mayWatch = (myself: Myself): boolean =>
  may(myself, 'view_system_monitoring') || may(myself, 'staff');

/** The user menu is on each page, so it loads the dialog only when somebody opens it. */
export const loadStatusDialog = async () => (await import('./status-dialog.tsx')).StatusDialog;

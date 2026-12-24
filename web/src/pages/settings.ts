import type { MessageId } from '../text/catalog.ts';

/** The parts of the settings page, by their names in the address. */
export const settingsSections = {
  general: 'settings-general',
  documents: 'settings-documents',
  permissions: 'settings-permissions',
  notifications: 'settings-notifications',
} as const satisfies Record<string, MessageId>;

export type SettingsSection = keyof typeof settingsSections;

export const isSettingsSection = (name: string): name is SettingsSection =>
  Object.hasOwn(settingsSections, name);

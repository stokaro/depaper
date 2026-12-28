import type { MessageId } from '../text/catalog.ts';

/** The parts of the page for the application configuration, by their names in the address. */
export const configurationSections = {
  general: 'settings-general',
  ocr: 'config-ocr',
  barcodes: 'config-barcodes',
  ai: 'config-ai',
} as const satisfies Record<string, MessageId>;

export type ConfigurationSection = keyof typeof configurationSections;

export const isConfigurationSection = (name: string): name is ConfigurationSection =>
  Object.hasOwn(configurationSections, name);

import type { components } from '../api/schema.ts';
import type { ConfigurationSection } from '../pages/configuration.ts';
import type { PlainMessageId } from '../text/catalog.ts';

export type Configuration = components['schemas']['ApplicationConfiguration'];

/** What one form saves. The logo is a file, and it goes to the server at once. */
export type Fields = Omit<
  Configuration,
  'id' | 'app_logo' | 'externally_configured_variables' | 'settings_in_use'
>;
export type Setting = keyof Fields;

interface Choice {
  id: string;
  /** A technical name is the same in all languages. */
  name: PlainMessageId | { technical: string };
  /** Depaper does the same as for another choice. Only a value from an old installation shows it. */
  isOld?: boolean;
}

export type Form =
  | { form: 'text' | 'yes-no' | 'secret' | 'options' | 'mapping' }
  | { form: 'number'; isWhole: boolean; first: number; last?: number }
  | { form: 'choice'; choices: readonly Choice[] };

export type Entry = Form & {
  label: PlainMessageId;
  hint?: PlainMessageId;
  /** What stands in the place of a value that does not exist. */
  nothing?: PlainMessageId;
  /** The same for the number 0. */
  zero?: PlainMessageId;
};

const technical = (id: string, name: string): Choice => ({ id, name: { technical: name } });
const text = { form: 'text' } as const;
const yesNo = { form: 'yes-no' } as const;
const secret = { form: 'secret' } as const;
const count = { form: 'number', isWhole: true, first: 1 } as const;

/** All settings of the application configuration that have a value. */
export const settings: Readonly<Record<Setting, Entry>> = {
  app_title: { ...text, label: 'config-title', hint: 'config-title-hint', nothing: 'config-title-none' },

  mode: {
    form: 'choice',
    label: 'config-mode',
    choices: [
      { id: 'auto', name: 'config-mode-auto' },
      { id: 'redo', name: 'config-mode-redo' },
      { id: 'force', name: 'config-mode-force' },
      { id: 'off', name: 'config-mode-off' },
    ],
  },
  language: { ...text, label: 'config-languages', hint: 'config-languages-hint' },
  pages: { ...count, label: 'config-pages', hint: 'config-pages-hint', nothing: 'config-pages-all' },
  archive_file_generation: {
    form: 'choice',
    label: 'config-archive',
    choices: [
      { id: 'auto', name: 'config-archive-auto' },
      { id: 'always', name: 'config-archive-always' },
      { id: 'never', name: 'config-archive-never' },
    ],
  },
  output_type: {
    form: 'choice',
    label: 'config-output',
    hint: 'config-output-hint',
    choices: [
      { ...technical('pdfa', 'PDF/A-2b'), isOld: true },
      technical('pdfa-1', 'PDF/A-1b'),
      technical('pdfa-2', 'PDF/A-2b'),
      technical('pdfa-3', 'PDF/A-3b'),
      technical('pdf', 'PDF'),
    ],
  },
  color_conversion_strategy: {
    form: 'choice',
    label: 'config-colors',
    choices: [
      { id: 'LeaveColorUnchanged', name: 'config-colors-keep' },
      { id: 'Gray', name: 'config-colors-gray' },
      { id: 'RGB', name: 'config-colors-keep', isOld: true },
      { id: 'UseDeviceIndependentColor', name: 'config-colors-keep', isOld: true },
      { id: 'CMYK', name: 'config-colors-keep', isOld: true },
    ],
  },
  image_dpi: {
    ...count,
    last: 9600,
    label: 'config-dpi',
    hint: 'config-dpi-hint',
    nothing: 'config-none',
  },
  max_image_pixels: {
    form: 'number',
    isWhole: true,
    first: 1,
    label: 'config-pixels',
    hint: 'config-pixels-hint',
    zero: 'config-no-limit',
  },
  unpaper_clean: {
    form: 'choice',
    label: 'config-clean',
    choices: [
      { id: 'none', name: 'config-clean-none' },
      { id: 'clean', name: 'config-clean-reading' },
      { id: 'clean-final', name: 'config-clean-final' },
    ],
  },
  deskew: { ...yesNo, label: 'config-deskew' },
  rotate_pages: { ...yesNo, label: 'config-rotate' },
  rotate_pages_threshold: {
    form: 'number',
    isWhole: false,
    first: 0,
    label: 'config-rotate-from',
    hint: 'config-rotate-from-hint',
  },
  user_args: { form: 'options', label: 'config-options', hint: 'config-options-hint' },

  remote_ocr_engine: {
    form: 'choice',
    label: 'config-service',
    choices: [technical('azureai', 'Azure AI')],
  },
  remote_ocr_endpoint: { ...text, label: 'config-address' },
  remote_ocr_api_key: { ...secret, label: 'config-key' },
  remote_ocr_mode: {
    form: 'choice',
    label: 'config-remote-mode',
    hint: 'config-remote-mode-hint',
    choices: [
      { id: 'always', name: 'config-remote-always' },
      { id: 'workflow_only', name: 'config-remote-workflow' },
    ],
  },

  barcodes_enabled: { ...yesNo, label: 'config-separator' },
  barcode_string: { ...text, label: 'config-separator-text' },
  barcode_retain_split_pages: { ...yesNo, label: 'config-separator-keep' },
  barcode_enable_tiff_support: { ...yesNo, label: 'config-barcode-tiff' },
  barcode_upscale: { form: 'number', isWhole: false, first: 1, label: 'config-barcode-upscale' },
  barcode_dpi: { ...count, label: 'config-barcode-dpi' },
  barcode_max_pages: { ...count, label: 'config-barcode-pages' },
  barcode_enable_asn: { ...yesNo, label: 'config-asn' },
  barcode_asn_prefix: { ...text, label: 'config-asn-prefix' },
  barcode_enable_tag: { ...yesNo, label: 'config-tags' },
  barcode_tag_mapping: { form: 'mapping', label: 'config-tag-mapping', hint: 'config-tag-mapping-hint' },
  barcode_tag_split: { ...yesNo, label: 'config-tag-split' },
  barcode_store_values: { ...yesNo, label: 'config-barcode-values' },

  ai_enabled: { ...yesNo, label: 'config-ai-on' },
  llm_backend: {
    form: 'choice',
    label: 'config-service',
    choices: [technical('openai-like', 'OpenAI API'), technical('ollama', 'Ollama')],
  },
  llm_model: { ...text, label: 'config-model' },
  llm_endpoint: { ...text, label: 'config-address' },
  llm_api_key: { ...secret, label: 'config-key' },
  llm_context_size: { ...count, label: 'config-context' },
  llm_request_timeout: { ...count, label: 'config-timeout' },
  llm_output_language: { ...text, label: 'config-answer-language' },
  llm_embedding_backend: {
    form: 'choice',
    label: 'config-service',
    choices: [
      technical('openai-like', 'OpenAI API'),
      technical('huggingface', 'Hugging Face'),
      technical('ollama', 'Ollama'),
    ],
  },
  llm_embedding_model: { ...text, label: 'config-model' },
  llm_embedding_endpoint: { ...text, label: 'config-address' },
  llm_embedding_api_key: { ...secret, label: 'config-key' },
  llm_embedding_chunk_size: { ...count, label: 'config-chunk' },
};

export interface Part {
  title: PlainMessageId;
  settings: readonly Setting[];
  /** The tasks of a function that does not exist yet. Remove them together with the task. */
  planned?: number[];
  /** What an administrator should know before a change here. */
  note?: PlainMessageId;
}

/** The groups of each part of the page. The first part begins with the logo. */
export const parts: Readonly<Record<ConfigurationSection, readonly Part[]>> = {
  general: [{ title: 'settings-appearance', settings: ['app_title'] }],
  ocr: [
    { title: 'config-reading', settings: ['mode', 'language', 'pages'] },
    {
      title: 'config-archive-file',
      settings: ['archive_file_generation', 'output_type', 'color_conversion_strategy'],
    },
    {
      title: 'config-scans',
      settings: [
        'deskew',
        'rotate_pages',
        'rotate_pages_threshold',
        'unpaper_clean',
        'image_dpi',
        'max_image_pixels',
      ],
    },
    { title: 'config-more', settings: ['user_args'] },
    {
      title: 'config-remote',
      settings: ['remote_ocr_engine', 'remote_ocr_endpoint', 'remote_ocr_api_key', 'remote_ocr_mode'],
      planned: [200],
      note: 'config-remote-note',
    },
  ],
  barcodes: [
    {
      title: 'config-separators',
      settings: ['barcodes_enabled', 'barcode_string', 'barcode_retain_split_pages'],
      planned: [193],
    },
    {
      title: 'config-barcode-search',
      settings: ['barcode_enable_tiff_support', 'barcode_upscale', 'barcode_dpi', 'barcode_max_pages'],
      planned: [193],
    },
    { title: 'config-asn-group', settings: ['barcode_enable_asn', 'barcode_asn_prefix'], planned: [194] },
    {
      title: 'config-tag-group',
      settings: ['barcode_enable_tag', 'barcode_tag_mapping', 'barcode_tag_split'],
      planned: [195],
    },
    { title: 'config-barcode-contents', settings: ['barcode_store_values'], planned: [196] },
  ],
  ai: [
    {
      title: 'config-llm',
      settings: [
        'ai_enabled',
        'llm_backend',
        'llm_model',
        'llm_endpoint',
        'llm_api_key',
        'llm_context_size',
        'llm_request_timeout',
        'llm_output_language',
      ],
      planned: [209],
      note: 'config-llm-note',
    },
    {
      title: 'config-embedding',
      settings: [
        'llm_embedding_backend',
        'llm_embedding_model',
        'llm_embedding_endpoint',
        'llm_embedding_api_key',
        'llm_embedding_chunk_size',
      ],
      planned: [209, 211],
      note: 'config-embedding-note',
    },
  ],
};

const names = Object.keys(settings) as Setting[];

/** Without what belongs to the server or goes there in another way. */
export const fieldsOf = (configuration: Configuration): Fields =>
  Object.fromEntries(names.map((name) => [name, configuration[name]])) as unknown as Fields;

/** The part of the page that has this setting. */
export const sectionOf = (name: string): ConfigurationSection =>
  (Object.keys(parts) as ConfigurationSection[]).find((section) =>
    parts[section].some((part) => (part.settings as readonly string[]).includes(name)),
  ) ?? 'general';

export const isSetting = (name: string): name is Setting => Object.hasOwn(settings, name);

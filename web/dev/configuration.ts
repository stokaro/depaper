/** The application configuration of the synthetic archive: what is saved, and what counts. */

import { type Configuration, type Setting, settings } from '../src/configuration/table.ts';

const mask = '**********';
const json = (body: unknown, status = 200): Response => Response.json(body, { status });

/** The variables that somebody has set on this server. The last one has a wrong value. */
const outside = {
  PAPERLESS_OCR_LANGUAGE: 'deu+eng',
  PAPERLESS_CONSUMER_ENABLE_BARCODES: true,
  PAPERLESS_OCR_IMAGE_DPI: undefined,
} as const;

const defaults: Partial<Record<Setting, unknown>> = {
  mode: 'auto',
  language: 'eng',
  archive_file_generation: 'auto',
  output_type: 'pdfa-2',
  color_conversion_strategy: 'LeaveColorUnchanged',
  unpaper_clean: 'clean',
  deskew: true,
  rotate_pages: true,
  rotate_pages_threshold: 12,
  max_image_pixels: 100_000_000,
  barcode_string: 'PATCHT',
  barcode_asn_prefix: 'ASN',
  barcode_enable_asn: false,
  barcode_enable_tag: false,
  barcode_enable_tiff_support: false,
  barcode_retain_split_pages: false,
  barcode_store_values: false,
  barcode_tag_split: false,
  ai_enabled: false,
  llm_context_size: 8192,
  llm_request_timeout: 120,
  barcode_max_pages: 0,
  barcode_dpi: 300,
  barcode_upscale: 0,
  barcode_tag_mapping: '{"TAG:(.*)": "\\\\g<1>"}',
};

const names = Object.keys(settings) as Setting[];

const others: Partial<Record<string, string>> = {
  archive_file_generation: 'ARCHIVE_FILE_GENERATION',
  app_title: 'APP_TITLE',
  app_logo: 'APP_LOGO',
  ai_enabled: 'AI_ENABLED',
  unpaper_clean: 'OCR_CLEAN',
  barcodes_enabled: 'CONSUMER_ENABLE_BARCODES',
  barcode_enable_tiff_support: 'CONSUMER_BARCODE_TIFF_SUPPORT',
  barcode_enable_asn: 'CONSUMER_ENABLE_ASN_BARCODE',
  barcode_asn_prefix: 'CONSUMER_ASN_BARCODE_PREFIX',
  barcode_enable_tag: 'CONSUMER_ENABLE_TAG_BARCODE',
  barcode_tag_mapping: 'CONSUMER_TAG_BARCODE_MAPPING',
  barcode_tag_split: 'CONSUMER_TAG_BARCODE_SPLIT',
  barcode_store_values: 'CONSUMER_STORE_BARCODE_VALUES',
};

function variableOf(name: string): string {
  const own = others[name];
  if (own) return `PAPERLESS_${own}`;
  const prefix = { barcode: 'CONSUMER_', remote: '', llm: 'AI_' }[name.split('_')[0] ?? ''] ?? 'OCR_';
  return `PAPERLESS_${prefix}${name.toUpperCase()}`;
}

const isLater = (name: string) => name.startsWith('llm_embedding_');

type Saved = Partial<Record<Setting, unknown>> & { app_logo?: string | null };

function inUse(saved: Saved, name: Setting | 'app_logo') {
  const variable = variableOf(name);
  if (isLater(name)) return { variable, has_effect: false, source: null, value: null };
  if (name === 'remote_ocr_engine') {
    const value = saved[name] ?? null;
    return {
      variable,
      has_effect: true,
      source: value ? 'configuration' : 'default',
      value,
      inactive_reason: value ? 'approval_required' : 'disabled',
    };
  }
  const set = outside[variable as keyof typeof outside];
  const options = saved.user_args ? (JSON.parse(String(saved.user_args)) as Record<string, unknown>) : {};
  if (name in options) return { variable, has_effect: true, source: 'user_args', value: options[name] };
  const isSecretValue = name === 'user_args' || name === 'app_logo' || name.endsWith('_api_key');
  if (saved[name] != null) {
    const value = isSecretValue ? null : saved[name];
    return { variable, has_effect: true, source: 'configuration', value };
  }
  const value = set ?? (name === 'app_logo' ? null : defaults[name]) ?? null;
  return { variable, has_effect: true, source: set ? 'environment' : 'default', value };
}

const answerOf = (saved: Saved): Configuration =>
  ({
    id: 1,
    app_logo: saved.app_logo ? `http://depaper.test${saved.app_logo}` : null,
    ...Object.fromEntries(
      names.map((name) => [
        name,
        settings[name].form === 'secret' && saved[name] ? mask : (saved[name] ?? null),
      ]),
    ),
    externally_configured_variables: Object.keys(outside),
    settings_in_use: Object.fromEntries(
      ([...names, 'app_logo'] as const).map((name) => [name, inUse(saved, name)]),
    ),
  }) as unknown as Configuration;

const picture = 'data:image/gif;base64,R0lGODlhAQABAIAAAAtUaP///yH5BAAAAAAALAAAAAABAAEAAAICRAEAOw==';

export function createConfiguration() {
  /** Each test user has an own configuration, so that the tests do not disturb each other. */
  const all = new Map<number, Saved>();
  const of = (user: number) => all.get(user) ?? {};
  return {
    /** What the interface shows of it on each page. */
    appearance: (user: number) => ({
      app_title: of(user).app_title ?? null,
      app_logo: of(user).app_logo ? picture : null,
    }),
    answer: async (user: number, request: Request): Promise<Response> => {
      const saved = of(user);
      if (request.method === 'GET') {
        const one = answerOf(saved);
        return json(new URL(request.url).pathname.endsWith('/config/') ? [one] : one);
      }
      if (request.method !== 'PATCH') return json({ detail: 'Not here.' }, 405);
      const type = request.headers.get('Content-Type') ?? '';
      if (type.startsWith('multipart/')) {
        const file = (await request.formData()).get('app_logo');
        if (!(file instanceof File) || !file.type.startsWith('image/'))
          return json({ app_logo: ['Depaper knows only JPEG, PNG, GIF and SVG files.'] }, 400);
        all.set(user, { ...saved, app_logo: `/logo/${file.name}` });
        return json(answerOf(of(user)));
      }
      const changes = (await request.json()) as Saved;
      if (changes.language && !/^[a-z_]+(\+[a-z_]+)*$/.test(String(changes.language)))
        return json({ language: ['Tesseract has no such language.'] }, 400);
      const kept = Object.entries(changes).filter(([, value]) => value !== mask);
      all.set(user, { ...saved, ...Object.fromEntries(kept) });
      return json(answerOf(of(user)));
    },
  };
}

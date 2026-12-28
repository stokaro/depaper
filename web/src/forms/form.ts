import type { components } from '../api/schema.ts';
import { noSharing, readSharing, type Sharing, writeSharing } from '../parts/sharing.ts';
import { type Area, type Size, scale } from './area.ts';

type Schemas = components['schemas'];
export type Template = Schemas['OcrTemplate'];
export type Zone = Omit<Schemas['OcrZone'], 'id'>;
export type Request = Schemas['OcrTemplateRequest'];
export type Form = Required<
  Omit<Request, 'expected' | 'owner' | 'set_permissions' | 'zones' | 'combine_formats'>
> & {
  sharing: Sharing;
  combine_formats: Record<string, string>;
  zones: Zone[];
};

export const blank = (owner: number): Form => ({
  name: '',
  enabled: true,
  matching_algorithm: 1,
  match: '',
  is_insensitive: true,
  sharing: { ...noSharing, owner },
  combine_formats: {},
  sample_document: null,
  source_width: 1240,
  source_height: 1754,
  zones: [],
});

export function read(template: Template): Form {
  const {
    name,
    enabled,
    match,
    matching_algorithm,
    is_insensitive,
    sample_document,
    source_width,
    source_height,
    combine_formats,
    zones,
  } = template;
  return {
    name,
    enabled,
    match,
    matching_algorithm: matching_algorithm as Form['matching_algorithm'],
    is_insensitive,
    sample_document,
    source_width,
    source_height,
    combine_formats: Object.fromEntries(
      Object.entries(combine_formats).map(([field, format]) => [field, String(format)]),
    ),
    sharing: readSharing(template),
    zones: zones.map(({ id: _, ...zone }) => zone),
  };
}

export const newZone = (name: string, size: Size, page: number, box: Area, order: number): Zone => ({
  name,
  page,
  order,
  ...box,
  target: 'title',
  custom_field: null,
  ocr_language: 'eng',
  date_format: '',
  transform: 'strip',
  validation_regex: '',
  zone_source_width: size.width,
  zone_source_height: size.height,
});
export const targetOf = (zone: Zone) =>
  zone.target === 'custom_field' ? String(zone.custom_field ?? '') : zone.target;
export const sourceOf = (form: Form, zone?: Zone): Size => ({
  width: zone?.zone_source_width ?? form.source_width,
  height: zone?.zone_source_height ?? form.source_height,
});
export const atPage = (form: Form, zone: Zone, size: Size): Area => scale(zone, sourceOf(form, zone), size);
export const fromPage = (zone: Zone, box: Area, size: Size): Zone => ({
  ...zone,
  ...box,
  zone_source_width: size.width,
  zone_source_height: size.height,
});

export function withZones(form: Form, zones: Zone[]): Form {
  const targets = new Set(zones.map(targetOf));
  const formats = Object.entries(form.combine_formats).filter(([field]) => targets.has(field));
  return { ...form, zones, combine_formats: Object.fromEntries(formats) };
}

const entries = (form: Form) =>
  Object.fromEntries(Object.entries(form.combine_formats).filter(([, value]) => value !== ''));
const fields = ({ sharing, ...rest }: Form) => rest;
const diff = <T extends object>(before: T, after: T): Partial<T> =>
  Object.fromEntries(
    Object.keys(after)
      .filter((key) => JSON.stringify(before[key as keyof T]) !== JSON.stringify(after[key as keyof T]))
      .map((key) => [key, after[key as keyof T]]),
  ) as Partial<T>;

/** Replacing the list gives every zone a new ID. Send it only for an edit of a zone. */
export function changes(first: Form, next: Form): Partial<Request> {
  return {
    ...diff(
      { ...fields(first), combine_formats: entries(first) },
      { ...fields(next), combine_formats: entries(next) },
    ),
    ...writeSharing(diff(first.sharing, next.sharing)),
  };
}

export const create = (form: Form): Request => ({
  ...fields(form),
  combine_formats: entries(form),
  ...writeSharing(form.sharing),
});

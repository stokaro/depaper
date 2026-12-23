/**
 * A synthetic archive for development and tests. All names and texts are
 * invented, and every run creates the same documents.
 */

import type { components } from '../src/api/schema.ts';

type Schemas = components['schemas'];

const correspondentNames = [
  'Alder & Finch Insurance',
  'Birkenfeld Stadtwerke',
  'Cobalt Telecom',
  'Dr. Ilse Marwitz',
  'Eastgate Property Management',
  'Fjord Bank',
  'Gemeinde Oberlinden',
  'Harbor Light Dental',
  'Ivanova Translations',
  'Juniper Road Primary School',
  'Kestrel Motors',
  'Länsipuisto Housing Cooperative',
];

const typeNames = ['Invoice', 'Contract', 'Letter', 'Bank statement', 'Receipt', 'Manual', 'Certificate'];

const tagDefinitions = [
  ['Inbox', '#1f6f8b'],
  ['Tax 2025', '#7a4b12'],
  ['Tax 2026', '#d9a441'],
  ['House', '#4f7a3a'],
  ['Car', '#8c2f39'],
  ['Health', '#c9d6df'],
  ['School', '#5b4a91'],
  ['Warranty', '#f2d0a4'],
  ['Waiting for reply', '#33475b'],
] as const;

const subjects: Record<string, string[]> = {
  Invoice: ['Annual water bill', 'Repair of the front door', 'Office chairs', 'Winter tires', 'Piano tuning'],
  Contract: ['Rental agreement', 'Fiber connection', 'Household insurance', 'Gym membership'],
  Letter: ['Change of address', 'Answer to the objection', 'Invitation to the owners’ meeting', 'Reminder'],
  'Bank statement': ['Checking account', 'Savings account', 'Credit card'],
  Receipt: ['Paint and brushes', 'Train ticket', 'Pharmacy', 'Garden soil'],
  Manual: ['Dishwasher', 'Heat pump', 'Camera'],
  Certificate: ['First aid course', 'Vaccination', 'Chimney inspection'],
};

/** A small random number generator with a fixed start, so that every run agrees. */
function randomNumbers(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 2 ** 32;
  };
}

function textColorOn(background: string): string {
  const [red, green, blue] = [1, 3, 5].map((start) => {
    const part = Number.parseInt(background.slice(start, start + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.179 ? '#000000' : '#ffffff';
}

export interface Archive {
  documents: Schemas['Document'][];
  correspondents: Schemas['Correspondent'][];
  documentTypes: Schemas['DocumentType'][];
  tags: Schemas['Tag'][];
}

type Named = Pick<Schemas['Document'], 'id' | 'title' | 'created'>;

/** Fills in what the server also sends and what the interface does not show yet. */
export function completeDocument(fields: Named & Partial<Schemas['Document']>): Schemas['Document'] {
  const added = `${fields.created}T12:00:00Z`;
  return {
    content: '',
    correspondent: null,
    document_type: null,
    storage_path: null,
    tags: [],
    created_date: fields.created,
    added,
    modified: added,
    deleted_at: null,
    archive_serial_number: null,
    original_file_name: `${fields.title}.pdf`,
    archived_file_name: null,
    mime_type: 'application/pdf',
    page_count: 1,
    root_document: null,
    is_shared_by_requester: false,
    notes: [],
    custom_fields: [],
    duplicate_documents: [],
    versions: [],
    owner: null,
    user_can_change: true,
    ...fields,
  };
}

const completeLabel = (name: string, index: number) => ({
  id: index + 1,
  name,
  slug: name.toLowerCase().replace(/\W+/g, '-'),
  match: '',
  matching_algorithm: 6,
  is_insensitive: true,
  document_count: 0,
  owner: null,
  user_can_change: true,
});

export function createArchive(count = 10_000): Archive {
  const random = randomNumbers(20261222);
  const pick = <T>(values: readonly T[]): T => values[Math.floor(random() * values.length)] as T;
  const firstDay = Date.UTC(2012, 0, 2);
  const days = 5400;

  const documents = Array.from({ length: count }, (_, index) => {
    const id = index + 1;
    const typeIndex = Math.floor(random() * typeNames.length);
    const subject = pick(subjects[typeNames[typeIndex] as string] ?? []);
    const created = new Date(firstDay + Math.floor(random() * days) * 86_400_000).toISOString().slice(0, 10);
    const tags = tagDefinitions.flatMap((_tag, position) => (random() < 0.16 ? [position + 1] : []));
    return completeDocument({
      id,
      title: id % 997 === 0 ? '' : `${subject} ${created.slice(0, 4)}`,
      created,
      correspondent: random() < 0.08 ? null : Math.floor(random() * correspondentNames.length) + 1,
      document_type: random() < 0.05 ? null : typeIndex + 1,
      tags,
      archive_serial_number: random() < 0.3 ? id + 1000 : null,
      page_count: 1 + Math.floor(random() ** 3 * 24),
    });
  });

  return {
    documents,
    correspondents: correspondentNames.map(completeLabel),
    documentTypes: typeNames.map(completeLabel),
    tags: tagDefinitions.map(([name, color], index) => ({
      ...completeLabel(name, index),
      is_inbox_tag: index === 0,
      parent: null,
      children: [],
      color,
      text_color: textColorOn(color),
    })),
  };
}

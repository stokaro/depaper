/**
 * The pictures of saved views, drawn for Depaper on a grid of 16. The names are a part of the contract, because the
 * views of older installations have them. An unknown name gets the picture of `funnel`.
 */

const sheet = 'M4 2h5.5l3 3v9H4zM9.5 2v3h3';
const circle = 'M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12';

export const pictures = {
  archive: 'M2 3h12v3H2zM3 6v7h10V6M6.5 9h3',
  bank: 'M2 6.5L8 3l6 3.5zM3.5 7v5M6.5 7v5M9.5 7v5M12.5 7v5M2 13.5h12',
  basket: 'M2 6.5h12l-1.5 7h-9zM5 6.5l2-4M11 6.5l-2-4',
  bell: 'M4 11V7a4 4 0 0 1 8 0v4l1 1.5H3zM7 14h2',
  bookmark: 'M4 2.5h8v11l-4-3-4 3z',
  boxes: 'M5 2.5h6V7H5zM2 8.5h5.5v5H2zM8.5 8.5H14v5H8.5z',
  briefcase: 'M2 5h12v8H2zM6 5V3h4v2M2 8.5h12',
  building: 'M4 2.5h8v11H4zM6.5 5.5h.01M9.5 5.5h.01M6.5 8h.01M9.5 8h.01M7 13.5V11h2v2.5',
  calculator: 'M3.5 2.5h9v11h-9zM6 5h4M6 8h.01M8 8h.01M10 8h.01M6 11h.01M8 11h.01M10 11h.01',
  calendar: 'M2.5 4h11v9.5h-11zM2.5 7h11M5.5 2.5V5M10.5 2.5V5',
  camera: 'M2 5h3l1-2h4l1 2h3v8H2zM8 11a2 2 0 1 0 0-4 2 2 0 0 0 0 4',
  'card-checklist': 'M2 3h12v10H2zM4.5 6.2l.8.8 1.2-1.6M9 6.5h2.5M4.5 9.9l.8.8 1.2-1.6M9 10h2.5',
  cash: 'M2 4.5h12v7H2zM8 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3M4 8h.01M12 8h.01',
  'chat-left-text': 'M2 3h12v8H6l-3 2.5V11H2zM5 6h6M5 8.3h4',
  'check-circle': `${circle}M5.5 8.2L7.3 10l3.2-3.8`,
  clipboard: 'M3.5 3.5h9v10h-9zM6 2.5h4v2H6z',
  'clock-history': 'M3 5.5A6 6 0 1 1 2 8M3 2.5v3h3M8 5v3.2l2 1.3',
  'credit-card': 'M2 4h12v8.5H2zM2 7h12M4.5 10h2',
  download: 'M8 2.5V10M5 7.2L8 10l3-2.8M2.5 13.5h11',
  envelope: 'M2 4h12v8.5H2zM2 4.5L8 9l6-4.5',
  'exclamation-triangle': 'M8 2.5l6 11H2zM8 6.5v3M8 11.6h.01',
  'file-earmark': sheet,
  'file-earmark-check': `${sheet}M6 9.5l1.4 1.4L10 7.9`,
  'file-earmark-lock': `${sheet}M6.2 8.8h4v3h-4zM7 8.8V8a1.2 1.2 0 0 1 2.4 0v.8`,
  'file-earmark-medical': `${sheet}M8.2 7.2v4M6.2 9.2h4`,
  'file-earmark-person': `${sheet}M8.2 9a1.2 1.2 0 1 0 0-2.4 1.2 1.2 0 0 0 0 2.4M6 12a2.2 2.2 0 0 1 4.4 0`,
  'file-earmark-spreadsheet': `${sheet}M6 7.5h4.5v4H6zM6 9.5h4.5M8.2 7.5v4`,
  'file-text': 'M3.5 2h9v12h-9zM6 5h4M6 8h4M6 11h2.5',
  files: 'M5 2h7.5v9.5H5zM5 4.5H3V14h7v-2.5',
  folder: 'M2 3.5h4l1.5 2H14V13H2z',
  funnel: 'M2.5 3h11l-4 5v5l-3-1.5V8z',
  gear: 'M8 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3M8 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M8 4V2M8 14v-2M4 8H2M14 8h-2M5.2 5.2L3.8 3.8M12.2 12.2l-1.4-1.4M5.2 10.8l-1.4 1.4M12.2 3.8l-1.4 1.4',
  globe2: `${circle}M2 8h12M8 2C3.5 6 3.5 10 8 14M8 2c4.5 4 4.5 8 0 12`,
  hash: 'M6.5 2.5L5 13.5M11 2.5l-1.5 11M3 6h10.5M2.5 10.2H13',
  heart: 'M8 13.5L2.8 8.3a3 3 0 0 1 4.3-4.3l.9.9.9-.9a3 3 0 0 1 4.3 4.3z',
  house: 'M2.5 8L8 3l5.5 5M4 7v6.5h8V7M7 13.5V10h2v3.5',
  inbox: 'M2 9l2-5.5h8L14 9v4H2zM2 9h3.5l1 2h3l1-2H14',
  journals: 'M5 2h8v10H5zM5 4.5H3V14h8v-2M7.5 5h3',
  'list-task': 'M2.5 3h2v2h-2zM2.5 7h2v2h-2zM2.5 11h2v2h-2zM7 4h6.5M7 8h6.5M7 12h6.5',
  newspaper: 'M2 3h10v10.5H3.5A1.5 1.5 0 0 1 2 12zM12 6h2v6a1.5 1.5 0 0 1-1.5 1.5M4.5 5.5h5V8h-5zM4.5 10.5h5',
  paperclip: 'M12.5 7.5l-4.9 4.9a2.6 2.6 0 0 1-3.7-3.7l5.5-5.5a1.7 1.7 0 0 1 2.4 2.4l-5.1 5.1',
  people:
    'M5.5 7.5a2 2 0 1 0 0-4 2 2 0 0 0 0 4M1.5 13a4 4 0 0 1 8 0M11 7.5a1.8 1.8 0 1 0 0-3.6M11.5 9.5a3.5 3.5 0 0 1 3 3.5',
  person: 'M8 8a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5M3 13.5a5 5 0 0 1 10 0',
  printer: 'M4.5 6V2.5h7V6M4.5 11H2V6h12v5h-2.5M4.5 9h7v4.5h-7z',
  receipt: 'M3.5 2v12L5 13l1.5 1L8 13l1.5 1 1.5-1 1.5 1V2zM6 5.5h4M6 8.5h4',
  safe: 'M2 2.5h12v10H2zM8 9.7a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4M8 5.3V4M4 12.5V14M12 12.5V14',
  search: 'M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9M10.3 10.3L14 14',
  send: 'M2 7.5l12-5-4 11.5L7.5 9zM7.5 9L14 2.5',
  shop: 'M3 2.5h10l1 4a2 2 0 0 1-4 0 2 2 0 0 1-4 0 2 2 0 0 1-4 0zM3.5 8.5v5h9v-5M7 13.5v-3h2v3',
  stack: 'M8 2.5l6 3-6 3-6-3zM2 8.5l6 3 6-3M2 11.3L8 14l6-2.7',
  stars:
    'M6 3l1.2 3.3 3.3 1.2-3.3 1.2L6 12 4.8 8.7 1.5 7.5l3.3-1.2zM12 2v3M10.5 3.5h3M12 11v2.5M10.8 12.2h2.5',
  tag: 'M2.5 2.5H8l6 6L8.5 14l-6-6zM5.3 5.3h.01',
  tags: 'M1.5 4H6l5 5-4.5 4.5-5-5zM3.8 6.3h.01M8.5 4L14 9.2l-4 4.3',
  telephone:
    'M3 2.5h3L7 6 5.3 7.3a8 8 0 0 0 3.4 3.4L10 9l3.5 1v3a1 1 0 0 1-1 1A10 10 0 0 1 2 3.5a1 1 0 0 1 1-1z',
  truck:
    'M1.5 4h8v7h-8zM9.5 6.5h3l2 2.5v2h-5M4.5 13a1.3 1.3 0 1 0 0-2.6 1.3 1.3 0 0 0 0 2.6M11.5 13a1.3 1.3 0 1 0 0-2.6 1.3 1.3 0 0 0 0 2.6',
  'upc-scan': 'M2 5V2.5h2.5M11.5 2.5H14V5M14 11v2.5h-2.5M4.5 13.5H2V11M5 5.5v5M7 5.5v5M9 5.5v5M11 5.5v5',
  wallet2: 'M2 5l9.5-2.5V5M2 5h12v8.5H2zM11 9.3h.01',
} as const satisfies Record<string, string>;

export type PictureName = keyof typeof pictures;
export const pictureNames = Object.keys(pictures) as PictureName[];

export const pictureOf = (name: string): string =>
  Object.hasOwn(pictures, name) ? pictures[name as PictureName] : pictures.funnel;

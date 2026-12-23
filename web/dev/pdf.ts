/** Writes a small PDF with real text, so that the viewer has something to select and to search. */

import { createHash } from 'node:crypto';

/** PDF text strings in the encoding of the standard fonts. Characters outside Latin-1 become a question mark. */
function pdfString(text: string): string {
  const escaped = text.replace(/[\\()]/g, (character) => `\\${character}`);
  return `(${[...escaped]
    .map((character) => {
      const code = character.codePointAt(0) ?? 63;
      if (code > 255) return '?';
      return code > 126 ? `\\${code.toString(8).padStart(3, '0')}` : character;
    })
    .join('')})`;
}

const paragraph = [
  'This page belongs to a synthetic document of the Depaper project.',
  'The names, the dates and the amounts on it are invented.',
  'Please keep the paper original in the binder with the same number,',
  'and write to us if one of the pages is missing or hard to read.',
];

function pageContent(title: string, sender: string, page: number, pages: number): string {
  const lines = [
    `BT /F2 11 Tf 64 770 Td ${pdfString(sender)} Tj ET`,
    `BT /F2 18 Tf 64 700 Td ${pdfString(title)} Tj ET`,
    'BT /F1 11 Tf 15 TL 64 664 Td',
    ...Array.from({ length: 5 }, () => paragraph)
      .flat()
      .map((line) => `${pdfString(line)} Tj T*`),
    'ET',
    `BT /F1 9 Tf 64 48 Td ${pdfString(`Sheet ${page} of ${pages}`)} Tj ET`,
    '0.6 w 64 756 m 531 756 l S',
  ];
  return lines.join('\n');
}

/** Bytes 128 to 255 stand for themselves. The numbers in the table of a PDF count bytes. */
const bytes = (text: string) => Uint8Array.from(text, (character) => character.charCodeAt(0));

const textOf = (content: Uint8Array) => content.reduce((text, byte) => text + String.fromCharCode(byte), '');

const md5 = (...parts: Uint8Array[]) => createHash('md5').update(Buffer.concat(parts)).digest();

function rc4(key: Uint8Array, content: Uint8Array): Uint8Array {
  const state = Uint8Array.from({ length: 256 }, (_, index) => index);
  const swap = (one: number, other: number) => {
    [state[one], state[other]] = [state[other] as number, state[one] as number];
  };
  for (let index = 0, place = 0; index < 256; index += 1) {
    place = (place + (state[index] as number) + (key[index % key.length] as number)) & 255;
    swap(index, place);
  }
  let place = 0;
  return content.map((byte, position) => {
    const index = (position + 1) & 255;
    place = (place + (state[index] as number)) & 255;
    swap(index, place);
    return byte ^ (state[((state[index] as number) + (state[place] as number)) & 255] as number);
  });
}

/** The filling that the PDF standard adds to a short phrase, and a fixed ID of the file. */
const filling = Uint8Array.from(
  Buffer.from('28bf4e5e4e758a4164004e56fffa01082e2e00b6d0683e802f0ca9fe6453697a', 'hex'),
);
const fileId = Uint8Array.from(Buffer.from('6465706170657220746573742066696c', 'hex'));
const hex = (content: Uint8Array) => `<${Buffer.from(content).toString('hex')}>`;

/** The oldest protection of PDF files (40 bits). It is enough to ask for the phrase. */
function lockWith(phrase: string) {
  const padded = Uint8Array.from([...bytes(phrase), ...filling].slice(0, 32));
  const owner = rc4(md5(padded).subarray(0, 5), padded);
  const key = md5(padded, owner, Uint8Array.from([252, 255, 255, 255]), fileId).subarray(0, 5);
  const entry = `/Filter /Standard /V 1 /R 2 /P -4 /O ${hex(owner)} /U ${hex(rc4(key, filling))}`;
  return {
    trailer: `/Encrypt << ${entry} >> /ID [${hex(fileId)} ${hex(fileId)}]`,
    stream: (object: number, content: string) => {
      const number = Uint8Array.from([object & 255, (object >> 8) & 255, 0, 0, 0]);
      return textOf(rc4(md5(key, number).subarray(0, 10), bytes(content)));
    },
  };
}

const perGroup = 50;

export interface PdfExtras {
  /** It stands on the first page and brings no picture of its own. */
  note?: string;
  /** More objects of the kind annotation for the first page, in the language of PDF. */
  annotations?: string[];
  /** More entries for the catalog, for example an action that runs when the file opens. */
  catalog?: string;
  /** The file opens only with it. */
  phrase?: string;
}

export function createPdf(
  title: string,
  sender: string,
  pages: number,
  { note, annotations = [], catalog = '', phrase }: PdfExtras = {},
): Uint8Array {
  const lock = phrase === undefined ? undefined : lockWith(phrase);
  const onFirstPage = note
    ? [
        `<< /Type /Annot /Subtype /Text /Name /Note /Rect [500 780 520 800] /Contents ${pdfString(note)} >>`,
        ...annotations,
      ]
    : annotations;
  // A long file has groups of pages, as real programs make them. A viewer finds a page without the others.
  const groupSize = Math.min(pages, perGroup);
  const groups = Array.from({ length: Math.ceil(pages / groupSize) }, (_, group) => {
    const count = Math.min(groupSize, pages - group * groupSize);
    const kids = Array.from({ length: count }, (_, index) => `${5 + (group * groupSize + index) * 2} 0 R`);
    return `/Type /Pages /Count ${count} /Kids [${kids.join(' ')}]`;
  });
  const isGrouped = groups.length > 1;
  const groupNumber = (group: number) => (isGrouped ? 5 + pages * 2 + group : 2);
  const objects: string[] = [
    `<< /Type /Catalog /Pages 2 0 R ${catalog} >>`,
    isGrouped
      ? `<< /Type /Pages /Count ${pages} /Kids [${groups.map((_, group) => `${groupNumber(group)} 0 R`).join(' ')}] >>`
      : `<< ${groups[0]} >>`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>',
  ];
  for (let page = 1; page <= pages; page += 1) {
    const text = pageContent(title, sender, page, pages);
    const number = objects.length + 2;
    const content = lock ? lock.stream(number, text) : text;
    objects.push(
      `<< /Type /Page /Parent ${groupNumber(Math.floor((page - 1) / groupSize))} 0 R /MediaBox [0 0 595 842] /Contents ${number} 0 R ` +
        `/Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> ${page === 1 ? `/Annots [${onFirstPage.join(' ')}]` : ''} >>`,
      `<< /Length ${content.length} >>\nstream\n${content}\nendstream`,
    );
  }

  if (isGrouped) objects.push(...groups.map((group) => `<< ${group} /Parent 2 0 R >>`));

  let file = '%PDF-1.7\n';
  const offsets = objects.map((body, index) => {
    const offset = file.length;
    file += `${index + 1} 0 obj\n${body}\nendobj\n`;
    return offset;
  });
  const start = file.length;
  const rows = offsets.map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`).join('');
  file += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${rows}`;
  file += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R ${lock?.trailer ?? ''} >>\nstartxref\n${start}\n%%EOF\n`;
  return bytes(file);
}

/** Writes a small PDF with real text, so that the viewer has something to select and to search. */

const encoder = new TextEncoder();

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

const annotation = (note: string) =>
  `/Annots [<< /Type /Annot /Subtype /Text /Name /Note /Rect [500 780 520 800] /Contents ${pdfString(note)} >>]`;

/** The note, if there is one, stands on the first page and brings no picture of its own. */
export function createPdf(title: string, sender: string, pages: number, note?: string): Uint8Array {
  const objects: string[] = [
    '<< /Type /Catalog /Pages 2 0 R /Lang (en) >>',
    `<< /Type /Pages /Count ${pages} /Kids [${Array.from({ length: pages }, (_, index) => `${5 + index * 2} 0 R`).join(' ')}] >>`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>',
  ];
  for (let page = 1; page <= pages; page += 1) {
    const content = pageContent(title, sender, page, pages);
    objects.push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents ${objects.length + 2} 0 R ` +
        `/Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> ${page === 1 && note ? annotation(note) : ''} >>`,
      `<< /Length ${encoder.encode(content).length} >>\nstream\n${content}\nendstream`,
    );
  }

  let file = '%PDF-1.7\n';
  const offsets = objects.map((body, index) => {
    const offset = file.length;
    file += `${index + 1} 0 obj\n${body}\nendobj\n`;
    return offset;
  });
  const start = file.length;
  const rows = offsets.map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`).join('');
  file += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${rows}`;
  file += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`;
  return encoder.encode(file);
}

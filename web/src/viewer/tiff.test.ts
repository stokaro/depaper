import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { pdfFromTiff, TiffProblem } from './tiff.ts';

const folder = join(import.meta.dirname, '../../dev/tiff');
const read = (name: string) => new Uint8Array(readFileSync(join(folder, `${name}.tif`)));
const textOf = (pdf: Uint8Array) => Buffer.from(pdf).toString('latin1');

// The browser tests show that the pictures are right. These here are about files that are wrong.
describe('a TIFF file as a PDF', () => {
  it('has all pages, and each object is where the table says', () => {
    const pdf = textOf(pdfFromTiff(read('pages')));
    expect(pdf).toContain('/Count 3');
    const rows = [...pdf.matchAll(/^(\d{10}) 00000 n $/gm)].map(([, place]) => Number(place));
    expect(rows.length).toBeGreaterThan(9);
    rows.forEach((place, index) => {
      expect(pdf.slice(place).startsWith(`${index + 1} 0 obj\n`)).toBe(true);
    });
  });

  it('changes its width and height when the picture lies on its side', () => {
    expect(textOf(pdfFromTiff(read('lzw')))).toContain('/MediaBox [0 0 240 320]');
    expect(textOf(pdfFromTiff(read('turned')))).toContain('/MediaBox [0 0 320 240]');
  });

  it('is refused if the file is not a TIFF file, or a kind that a PDF does not know', () => {
    const wrong = (at: number, ...values: number[]) => {
      const file = read('g4');
      file.set(values, at);
      return () => pdfFromTiff(file);
    };
    expect(() => pdfFromTiff(new Uint8Array())).toThrow(TiffProblem);
    expect(() => pdfFromTiff(new TextEncoder().encode('%PDF-1.7'))).toThrow('no TIFF file');
    expect(wrong(2, 43)).toThrow('form of TIFF');
    // The first list of tags is its own successor.
    const file = read('g4');
    const view = new DataView(file.buffer);
    const first = view.getUint32(4, true);
    view.setUint32(first + 2 + view.getUint16(first, true) * 12, first, true);
    expect(() => pdfFromTiff(file)).toThrow('no end');
  });

  it('fails in one way for each damage, and never becomes much larger than the file', () => {
    let refused = 0;
    let largest = 0;
    for (const name of readdirSync(folder)) {
      const good = read(name.replace('.tif', ''));
      const damage = (file: Uint8Array) => {
        try {
          largest = Math.max(largest, pdfFromTiff(file).length);
        } catch (error) {
          if (!(error instanceof TiffProblem)) throw error;
          refused += 1;
        }
      };
      for (let length = 0; length < good.length; length += 7) damage(good.subarray(0, length));
      const tags = new DataView(good.buffer).getUint32(4, good[0] === 0x49);
      for (let at = tags; at < Math.min(good.length, tags + 260); at += 1) {
        const file = good.slice();
        file[at] = 255;
        damage(file);
      }
    }
    expect(refused).toBeGreaterThan(500);
    expect(largest).toBeLessThan(3_000_000);
  });
});

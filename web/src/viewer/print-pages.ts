/** Draws the pages of a PDF as pictures for the printer. */

import { AnnotationMode, type PDFDocumentProxy, type PDFPageProxy } from 'pdfjs-dist/legacy/build/pdf.mjs';
import { loadPdf, type PdfOptions } from './pdf-file.ts';

export interface Sheet {
  picture: Blob;
  /** In points, 72 for each inch. */
  width: number;
  height: number;
}

interface Options extends Pick<PdfOptions, 'source' | 'password' | 'onQuestion'> {
  onPage: (page: number, pages: number) => void;
  signal: AbortSignal;
}

/** Dots for each inch. A long file gets fewer, because the browser has to keep all its pages. */
const dotsFor = (pages: number) => (pages > 30 ? 200 : 300);
/** The largest canvas of an iPhone. */
const mostDots = 16_000_000;

const isWide = (page: PDFPageProxy) => {
  const { width, height } = page.getViewport({ scale: 1 });
  return width > height;
};

async function draw(file: PDFDocumentProxy, { onPage, signal }: Options): Promise<Sheet[]> {
  const sheets: Sheet[] = [];
  const canvas = document.createElement('canvas');
  const areWide = isWide(await file.getPage(1));
  for (let number = 1; number <= file.numPages; number += 1) {
    signal.throwIfAborted();
    onPage(number, file.numPages);
    const page = await file.getPage(number);
    // All sheets lie in the printer in the same way, so a page with the other direction is turned.
    const rotation = (page.rotate + (isWide(page) === areWide ? 0 : 90)) % 360;
    const { width, height } = page.getViewport({ scale: 1, rotation });
    const scale = Math.min(dotsFor(file.numPages) / 72, Math.sqrt(mostDots / (width * height)));
    canvas.width = Math.floor(width * scale);
    canvas.height = Math.floor(height * scale);
    const viewport = page.getViewport({ scale, rotation });
    await page.render({ canvas, viewport, intent: 'print', annotationMode: AnnotationMode.ENABLE }).promise;
    const picture = await new Promise<Blob | null>((resolve) => {
      canvas.toBlob(resolve, 'image/jpeg', 0.92);
    });
    if (!picture) throw new Error('The browser has no memory for the page');
    sheets.push({ picture, width, height });
    page.cleanup();
  }
  return sheets;
}

/** Fails if the server does not send the whole file. Nobody wants half a contract on paper. */
export async function drawPages(options: Options): Promise<Sheet[]> {
  let fail: (reason: unknown) => void = () => {};
  const failure = new Promise<never>((_, reject) => {
    fail = reject;
  });
  const pdf = loadPdf({ ...options, onLost: fail });
  const stop = () => fail(options.signal.reason);
  options.signal.addEventListener('abort', stop);
  try {
    return await Promise.race([failure, pdf.file.then((file) => draw(file, options))]);
  } finally {
    options.signal.removeEventListener('abort', stop);
    pdf.close();
  }
}

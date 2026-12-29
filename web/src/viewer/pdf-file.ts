/**
 * Opens a PDF with PDF.js, for the viewer and for printing. The rest of the interface
 * does not know PDF.js, so it stays replaceable.
 */

// The normal build of PDF.js needs a browser from the last months. This one works in older browsers too.
import {
  GlobalWorkerOptions,
  getDocument,
  PasswordResponses,
  type PDFDocumentLoadingTask,
  type PDFDocumentProxy,
  version,
} from 'pdfjs-dist/legacy/build/pdf.mjs';
import workerAddress from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import type { StoredFile } from './file.ts';
import { FileParts } from './file-parts.ts';

GlobalWorkerOptions.workerSrc = workerAddress;

/** Character maps, fonts, decoders and signs that PDF.js loads by name. */
export const pdfParts = () => new URL(`assets/pdf/${version}/`, document.baseURI).href;

/** A file of the server, which is loaded in parts, or the PDF itself. */
export type PdfSource = StoredFile | Uint8Array<ArrayBuffer>;

export interface PdfOptions {
  source: PdfSource;
  password?: string | undefined;
  /** Loads only the pages that are visible. */
  isSparing?: boolean;
  /** The file is protected, and there is no password or a wrong one. The answer can come much later. */
  onQuestion: (answer: (password: string) => void, isWrong: boolean) => void;
  /** A part of the file did not arrive. The file waits for it until somebody calls `goOn`. */
  onLost: (error: Error) => void;
}

export interface PdfFile {
  file: Promise<PDFDocumentProxy>;
  /** Asks again for lost parts. Returns false if nothing is missing. */
  goOn(): boolean;
  /** Cancel requests but leave already rendered pages alone. */
  stopReading(): void;
  close(): void;
}

export function loadPdf({ source, password, isSparing = false, onQuestion, onLost }: PdfOptions): PdfFile {
  const closing = new AbortController();
  const { signal } = closing;
  const parts = pdfParts();
  let content: FileParts | Uint8Array;
  let loading: PDFDocumentLoadingTask | undefined;
  const load = async () => {
    content =
      source instanceof Uint8Array
        ? // PDF.js gives the bytes away to its worker, and this page can need them again.
          source.slice()
        : await FileParts.open({ file: source, isSparing, signal, onLost });
    signal.throwIfAborted();
    loading = getDocument({
      ...(content instanceof FileParts ? { range: content } : { data: content }),
      ...(password !== undefined && { password }),
      disableAutoFetch: isSparing,
      disableStream: isSparing,
      cMapUrl: `${parts}cmaps/`,
      standardFontDataUrl: `${parts}standard_fonts/`,
      wasmUrl: `${parts}wasm/`,
      iccUrl: `${parts}iccs/`,
    });
    loading.onPassword = (answer: (password: string) => void, reason: number) => {
      if (!signal.aborted) onQuestion(answer, reason === PasswordResponses.INCORRECT_PASSWORD);
    };
    return loading.promise;
  };
  return {
    file: load(),
    goOn: () => content instanceof FileParts && content.goOn(),
    stopReading: () => closing.abort(),
    close: () => {
      closing.abort();
      loading?.destroy();
    },
  };
}

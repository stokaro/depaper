import {
  displayOf,
  fetchFile,
  numberOf,
  previewAddress,
  type ShownFile,
  type StoredFile,
  TextTooLong,
} from './file.ts';
import { keepPassword, passwordOf } from './passwords.ts';
import type { PdfSource } from './pdf-file.ts';
import { printContent, sheetWith } from './print-area.ts';
import { readText } from './read-text.ts';

/** Bytes of a text that a browser can still put on paper. They are about 300 pages. */
const longestText = 1_000_000;

export type Question = { isWrong: boolean; answer: (password: string) => void };

interface Work {
  onQuestion: (question: Question | undefined) => void;
  onPage: (page: number, pages: number) => void;
  signal: AbortSignal;
}

async function printPages(file: StoredFile, source: PdfSource, work: Work): Promise<void> {
  const { onQuestion, onPage, signal } = work;
  const { drawPages } = await import('./print-pages.ts');
  const id = numberOf(file);
  let given = passwordOf(id);
  const sheets = await drawPages({
    source,
    password: given,
    signal,
    onQuestion: (answer, isWrong) => {
      keepPassword(id, undefined);
      const next = (password: string) => {
        given = password;
        answer(password);
      };
      onQuestion({ isWrong, answer: next });
    },
    onPage: (page, pages) => {
      if (page === 1) {
        onQuestion(undefined);
        if (given !== undefined) keepPassword(id, given);
      }
      onPage(page, pages);
    },
  });
  signal.throwIfAborted();
  const addresses = sheets.map(({ picture }) => URL.createObjectURL(picture));
  await printContent({
    content: sheets.map(({ width }, index) => sheetWith(addresses[index] ?? '', width)),
    // All of them have the same direction.
    isWide: () => sheets.some(({ width, height }) => width > height),
    free: () => addresses.forEach((address) => void URL.revokeObjectURL(address)),
  });
}

/** Opens the print dialog with the file as the preview shows it. */
export async function printFile(file: ShownFile, work: Work): Promise<void> {
  const { signal } = work;
  switch (displayOf(file)) {
    case 'pages':
      return printPages(file, file, work);
    case 'tiff': {
      const [content, { pdfFromTiff }] = await Promise.all([
        fetchFile(file, signal).then((response) => response.arrayBuffer()),
        import('./tiff.ts'),
      ]);
      return printPages(file, pdfFromTiff(new Uint8Array(content)), work);
    }
    case 'picture':
      return printContent({
        content: [sheetWith(previewAddress(file))],
        isWide: ([picture]) => !!picture && picture.naturalWidth > picture.naturalHeight,
      });
    case 'text': {
      const { content, isCut } = await readText(file, longestText, signal);
      if (isCut) throw new TextTooLong();
      const text = document.createElement('pre');
      text.textContent = content;
      return printContent({ content: [text], isWide: () => false });
    }
  }
}

/**
 * Connects the page view of PDF.js to one element. The rest of the interface
 * only sees this file, so PDF.js stays replaceable.
 */

import { AnnotationEditorType, AnnotationMode } from 'pdfjs-dist/legacy/build/pdf.mjs';
import {
  EventBus,
  LinkTarget,
  PDFFindController,
  PDFLinkService,
  PDFViewer,
} from 'pdfjs-dist/legacy/web/pdf_viewer.mjs';
import 'pdfjs-dist/legacy/web/pdf_viewer.css';
import { RequestError } from '../api/failure.ts';
import { UnreadableFile } from './file.ts';
import { loadPdf, type PdfOptions, pdfParts } from './pdf-file.ts';

/** A fixed size in percent, or a size that follows the window. */
export type Zoom = 'page-width' | 'page-fit' | `${number}`;

/** A text finds the whole phrase, a list finds each of its words. */
export type Query = string | string[];

export interface PdfState {
  pages: number;
  page: number;
  matches: { current: number; total: number } | null;
}

interface Options extends Omit<PdfOptions, 'onLost'> {
  container: HTMLDivElement;
  /** What is visible at first. */
  start: { page: number; zoom: Zoom; query: Query };
  /** Name of a page for screen readers. */
  pageName: (page: number) => string;
  onChange: (change: Partial<PdfState>) => void;
  /** The first page is visible. */
  onShown: () => void;
  /**
   * Also when only a part of the file did not arrive or is damaged. The other pages stay. A RequestError
   * says why the server did not send something.
   */
  onFailure: (error: Error) => void;
}

export interface PdfPages {
  goTo(page: number): void;
  zoom(zoom: Zoom): void;
  find(query: Query, direction: 'first' | 'next' | 'previous'): void;
  /** Asks again for the parts that did not arrive. Returns false if the file has to be opened again. */
  goOn(): boolean;
  pause(): void;
  close(): void;
}

/** PDF.js asks for its own texts here. Depaper shows none of them, and names the pages itself. */
const noTexts = {
  get: async () => null,
  translate: async () => {},
  translateOnce: async () => {},
  pause() {},
  resume() {},
};

export function openPdf({ container, start, pageName, ...options }: Options): PdfPages {
  const { onChange, onShown, onFailure } = options;
  const closing = new AbortController();
  const isClosed = () => closing.signal.aborted;
  const eventBus = new EventBus();
  const linkService = new PDFLinkService({
    eventBus,
    externalLinkTarget: LinkTarget.BLANK,
    externalLinkRel: 'noopener noreferrer nofollow',
  });
  const findController = new PDFFindController({ eventBus, linkService });
  // Without a scripting manager and without form fields, nothing in the file can run or send data.
  const viewerOptions = {
    container,
    eventBus,
    linkService,
    findController,
    annotationMode: AnnotationMode.ENABLE,
    // The editor of PDF.js would take files that the user drops anywhere on the page to upload them.
    annotationEditorMode: AnnotationEditorType.DISABLE,
    imageResourcesPath: `${pdfParts()}images/`,
    l10n: noTexts as never,
    // Missing in the types of PDF.js 6.5. It removes the listeners of the viewer.
    abortSignal: closing.signal,
  };
  const viewer = new PDFViewer(viewerOptions);
  linkService.setViewer(viewer);

  let zoom = start.zoom;
  const applyZoom = () => {
    if (!viewer.pagesCount) return;
    // PDF.js normally preserves the offset within the page when the scale changes.
    // Fit the whole page even when the toolbar changed the height during startup.
    const page = viewer.currentPageNumber;
    const changed = viewer.currentScaleValue !== zoom;
    const scale = viewer.currentScale;
    viewer.currentScaleValue = zoom;
    if (zoom === 'page-fit' && (changed || viewer.currentScale !== scale)) viewer.currentPageNumber = page;
  };
  const resized = new ResizeObserver(() => {
    // It has no size while the page is printed.
    if (container.clientWidth && (zoom === 'page-width' || zoom === 'page-fit')) applyZoom();
  });

  const find: PdfPages['find'] = (query, direction) => {
    if (!query.length) {
      eventBus.dispatch('findbarclose', { source: container });
      onChange({ matches: null });
      return;
    }
    eventBus.dispatch('find', {
      source: container,
      type: direction === 'first' ? '' : 'again',
      // PDF.js sorts the list that it gets.
      query: typeof query === 'string' ? query : [...query],
      caseSensitive: false,
      entireWord: false,
      highlightAll: true,
      findPrevious: direction === 'previous',
      matchDiacritics: false,
    });
  };

  eventBus.on('pagesinit', () => {
    for (const page of container.querySelectorAll<HTMLElement>('.page')) {
      page.setAttribute('aria-label', pageName(Number(page.dataset.pageNumber)));
    }
    applyZoom();
    const page = Math.min(start.page, viewer.pagesCount);
    if (page > 1) viewer.currentPageNumber = page;
    onChange({ pages: viewer.pagesCount, page });
    if (start.query.length) find(start.query, 'first');
    resized.observe(container);
  });
  eventBus.on('pagechanging', ({ pageNumber }: { pageNumber: number }) => onChange({ page: pageNumber }));
  eventBus.on('pagerendered', ({ error }: { error?: unknown }) => {
    if (isClosed()) return;
    onShown();
    if (error) onFailure(new UnreadableFile());
  });
  for (const name of ['updatefindmatchescount', 'updatefindcontrolstate']) {
    eventBus.on(name, ({ matchesCount }: { matchesCount: { current: number; total: number } }) =>
      onChange({ matches: matchesCount }),
    );
  }

  const pdf = loadPdf({ ...options, onLost: (error) => isClosed() || onFailure(error) });
  pdf.file.then(
    (file) => {
      if (isClosed()) return;
      // PDF.js reports each page that is still on its way when the reader leaves. That is no failure.
      const getPage = file.getPage.bind(file);
      const never = new Promise<never>(() => {});
      file.getPage = (page) =>
        getPage(page).catch((error) => {
          if (isClosed()) return never;
          onFailure(new UnreadableFile());
          throw error;
        });
      viewer.setDocument(file);
      linkService.setDocument(file, null);
    },
    (error) => isClosed() || onFailure(error instanceof RequestError ? error : new UnreadableFile()),
  );

  const pause = () => {
    closing.abort();
    resized.disconnect();
    pdf.stopReading();
  };
  return {
    goTo: (page) => {
      viewer.currentPageNumber = page;
    },
    zoom: (next) => {
      zoom = next;
      applyZoom();
    },
    find,
    goOn: pdf.goOn,
    pause,
    close: () => {
      pause();
      viewer.setDocument(null as never);
      pdf.close();
    },
  };
}

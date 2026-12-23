/**
 * Connects the page view of PDF.js to one element. The rest of the interface
 * only sees this file, so PDF.js stays replaceable.
 */

// The normal build of PDF.js needs a browser from the last months. This one works in older browsers too.
import {
  AnnotationEditorType,
  AnnotationMode,
  GlobalWorkerOptions,
  getDocument,
  version,
} from 'pdfjs-dist/legacy/build/pdf.mjs';
import workerAddress from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import {
  EventBus,
  LinkTarget,
  PDFFindController,
  PDFLinkService,
  PDFViewer,
} from 'pdfjs-dist/legacy/web/pdf_viewer.mjs';
import 'pdfjs-dist/legacy/web/pdf_viewer.css';

GlobalWorkerOptions.workerSrc = workerAddress;

/** A fixed size in percent, or a size that follows the window. */
export type Zoom = 'page-width' | 'page-fit' | `${number}`;

export interface PdfState {
  pages: number;
  page: number;
  matches: { current: number; total: number } | null;
}

interface Options {
  container: HTMLDivElement;
  address: string;
  /** Name of a page for screen readers. */
  pageName: (page: number) => string;
  onChange: (change: Partial<PdfState>) => void;
  onFailure: () => void;
}

export interface PdfPages {
  goTo(page: number): void;
  zoom(zoom: Zoom): void;
  find(words: string, direction: 'first' | 'next' | 'previous'): void;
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

export function openPdf({ container, address, pageName, onChange, onFailure }: Options): PdfPages {
  const files = new URL(`assets/pdf/${version}/`, document.baseURI).href;
  const closing = new AbortController();
  const eventBus = new EventBus();
  const linkService = new PDFLinkService({
    eventBus,
    externalLinkTarget: LinkTarget.BLANK,
    externalLinkRel: 'noopener noreferrer nofollow',
  });
  const findController = new PDFFindController({ eventBus, linkService });
  // Without a scripting manager and without form fields, nothing in the file can run or send data.
  const options = {
    container,
    eventBus,
    linkService,
    findController,
    annotationMode: AnnotationMode.ENABLE,
    // The editor of PDF.js would take files that the user drops anywhere on the page to upload them.
    annotationEditorMode: AnnotationEditorType.DISABLE,
    imageResourcesPath: `${files}images/`,
    l10n: noTexts as never,
    // Missing in the types of PDF.js 6.5. It removes the listeners of the viewer.
    abortSignal: closing.signal,
  };
  const viewer = new PDFViewer(options);
  linkService.setViewer(viewer);

  let zoom: Zoom = 'page-width';
  const applyZoom = () => {
    if (viewer.pagesCount) viewer.currentScaleValue = zoom;
  };
  const resized = new ResizeObserver(() => {
    if (zoom === 'page-width' || zoom === 'page-fit') applyZoom();
  });

  eventBus.on('pagesinit', () => {
    for (const page of container.querySelectorAll<HTMLElement>('.page')) {
      page.setAttribute('aria-label', pageName(Number(page.dataset.pageNumber)));
    }
    applyZoom();
    onChange({ pages: viewer.pagesCount, page: 1 });
    resized.observe(container);
  });
  eventBus.on('pagechanging', ({ pageNumber }: { pageNumber: number }) => onChange({ page: pageNumber }));
  for (const name of ['updatefindmatchescount', 'updatefindcontrolstate']) {
    eventBus.on(name, ({ matchesCount }: { matchesCount: { current: number; total: number } }) =>
      onChange({ matches: matchesCount }),
    );
  }

  const loading = getDocument({
    url: address,
    cMapUrl: `${files}cmaps/`,
    standardFontDataUrl: `${files}standard_fonts/`,
    wasmUrl: `${files}wasm/`,
    iccUrl: `${files}iccs/`,
  });
  loading.promise.then(
    (file) => {
      if (closing.signal.aborted) return;
      // PDF.js reports each page that is still on its way when the reader leaves. That is no failure.
      const getPage = file.getPage.bind(file);
      const never = new Promise<never>(() => {});
      file.getPage = (page) =>
        getPage(page).catch((error) => (closing.signal.aborted ? never : Promise.reject(error)));
      viewer.setDocument(file);
      linkService.setDocument(file, null);
    },
    () => closing.signal.aborted || onFailure(),
  );

  return {
    goTo: (page) => {
      viewer.currentPageNumber = page;
    },
    zoom: (next) => {
      zoom = next;
      applyZoom();
    },
    find: (words, direction) => {
      if (!words) {
        eventBus.dispatch('findbarclose', { source: container });
        onChange({ matches: null });
        return;
      }
      eventBus.dispatch('find', {
        source: container,
        type: direction === 'first' ? '' : 'again',
        query: words,
        caseSensitive: false,
        entireWord: false,
        highlightAll: true,
        findPrevious: direction === 'previous',
        matchDiacritics: false,
      });
    },
    close: () => {
      closing.abort();
      resized.disconnect();
      viewer.setDocument(null as never);
      loading.destroy();
    },
  };
}

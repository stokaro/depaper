import { useEffect, useRef, useState } from 'react';
import { useLanguage } from '../../text/language.tsx';
import type { PdfFile } from '../../viewer/pdf-file.ts';
import { mayPlan } from './plan.ts';

type Book = Awaited<PdfFile['file']>;
type Result = { book: Book } | { error: 'pdf-enter' | 'pdf-unreadable' | 'pdf-too-long' };

export function useOriginal(id: number, version: number, unlock: boolean) {
  const [result, setResult] = useState<Result>();
  useEffect(() => {
    if (unlock) return;
    let active = true;
    const fail = () => {
      if (active) setResult({ error: 'pdf-unreadable' });
    };
    let pdf: PdfFile | undefined;
    const open = async () => {
      const { loadPdf } = await import('../../viewer/pdf-file.ts');
      if (!active) return;
      pdf = loadPdf({
        source: { id, version, original: true },
        isSparing: true,
        onLost: fail,
        onQuestion: () => {
          if (active) setResult({ error: 'pdf-enter' });
        },
      });
      const book = await pdf.file;
      if (active) setResult(mayPlan(book.numPages) ? { book } : { error: 'pdf-too-long' });
    };
    open().catch(fail);
    return () => {
      active = false;
      pdf?.close();
    };
  }, [id, version, unlock]);
  return result;
}

/** Release the canvas when it leaves the scroll area. A scan can have hundreds of pages. */
export function Picture({ book, number, turn }: { book: Book; number: number; turn: number }) {
  const place = useRef<HTMLSpanElement>(null);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const box = place.current;
    if (!box) return;
    const observer = new IntersectionObserver(([entry]) => setVisible(!!entry?.isIntersecting));
    observer.observe(box);
    return () => observer.disconnect();
  }, []);
  return <span ref={place}>{visible && <Drawing key={turn} book={book} number={number} turn={turn} />}</span>;
}

function Drawing({ book, number, turn }: { book: Book; number: number; turn: number }) {
  const { text } = useLanguage();
  const element = useRef<HTMLCanvasElement>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    const canvas = element.current;
    if (!canvas) return;
    let active = true;
    const draw = async () => {
      const page = await book.getPage(number);
      if (!active) return;
      const rotation = turn + page.rotate;
      const { width, height } = page.getViewport({ scale: 1, rotation });
      const scale = 320 / Math.max(width, height);
      const viewport = page.getViewport({ scale, rotation });
      canvas.width = Math.max(1, Math.floor(viewport.width));
      canvas.height = Math.max(1, Math.floor(viewport.height));
      await page.render({ canvas, viewport }).promise;
      page.cleanup();
    };
    draw().catch(() => {
      if (active) setFailed(true);
    });
    return () => {
      active = false;
    };
  }, [book, number, turn]);
  return failed ? (
    <span>{text('pdf-unreadable')}</span>
  ) : (
    <canvas ref={element} role="img" aria-label={text('pdf-page', { number })} />
  );
}

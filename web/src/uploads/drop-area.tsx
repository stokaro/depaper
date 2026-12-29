import { useEffect, useRef, useState } from 'react';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { UploadIcon } from '../parts/start-icons.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './drop-area.module.css';
import { droppedFiles } from './dropped.ts';

/** Browsers repeat the event `dragover` a few times in a second while something is over the window. */
const silence = 1000;

/**
 * Takes files that are dropped anywhere in the window. Things that move inside
 * of the page have no files, so they do not count.
 */
export function DropArea({ disabled }: { disabled: boolean }) {
  const language = useLanguage();
  const { uploads } = useApp();
  const mayAdd = may(useMyself(), 'add_document') && !disabled;
  const [isReady, setIsReady] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => {
    const end = () => {
      clearTimeout(timer.current);
      setIsReady(false);
    };
    const over = (event: DragEvent) => {
      const { dataTransfer } = event;
      if (!dataTransfer?.types.includes('Files')) return;
      // Without this, the browser opens the file in the place of the page, also for a user without the right.
      event.preventDefault();
      dataTransfer.dropEffect = mayAdd ? 'copy' : 'none';
      setIsReady(mayAdd);
      // Not every browser tells when the files have left the window.
      clearTimeout(timer.current);
      timer.current = setTimeout(end, silence);
    };
    const leave = ({ relatedTarget }: DragEvent) => {
      if (!relatedTarget) end();
    };
    const drop = async (event: DragEvent) => {
      if (!event.dataTransfer?.types.includes('Files')) return;
      event.preventDefault();
      end();
      if (!mayAdd) return;
      const { files, unreadable } = await droppedFiles(event.dataTransfer);
      uploads.add(files);
      if (unreadable.length > 0) {
        const text = language.text('drop-unreadable', { count: unreadable.length });
        notify({ kind: 'alarm', text, details: unreadable.join(', ') });
      }
    };
    const events = { dragenter: over, dragover: over, dragleave: leave, drop, blur: end };
    for (const [name, listener] of Object.entries(events)) {
      window.addEventListener(name, listener as EventListener);
    }
    return () => {
      end();
      for (const [name, listener] of Object.entries(events)) {
        window.removeEventListener(name, listener as EventListener);
      }
    };
  }, [mayAdd, uploads, language]);

  if (!isReady) return null;
  return (
    <div className={styles.area}>
      <p>
        <UploadIcon />
        {language.text('drop-files')}
      </p>
    </div>
  );
}

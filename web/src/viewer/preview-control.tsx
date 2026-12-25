import { useEffect, useRef, useState } from 'react';
import { Popover } from 'react-aria-components';
import { Boundary } from '../parts/boundary.tsx';
import { PreviewIcon } from '../parts/icons.tsx';
import { UserText } from '../parts/user-text.tsx';
import { useLanguage } from '../text/language.tsx';
import { displayOf, type FileOf, fileOf, keyOf, previewWithWords, UnreadableFile } from './file.ts';
import { FileFailure } from './file-message.tsx';
import { FileView } from './file-view.tsx';
import styles from './preview-control.module.css';

/** Milliseconds of rest before the window opens, and the time to move the pointer into it. */
const opensAfter = 500;
const closesAfter = 250;

/** A list shows one window at a time. The pointer can be on one row and the focus on another. */
let closeOther = () => {};

/**
 * Opens the file of a document in a new tab. When the pointer or the keyboard rests on it, a small window
 * shows the file beside it. Nothing is loaded before that, so each row of a list can have one.
 */
export function PreviewControl({ document, words = [] }: { document: FileOf; words?: string[] }) {
  const { text } = useLanguage();
  const link = useRef<HTMLAnchorElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const [isOpen, setOpen] = useState(false);
  const file = fileOf(document);
  const title = file.title || text('untitled', { id: file.id });

  const change = (open: boolean, pause: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      if (open) {
        closeOther();
        closeOther = () => setOpen(false);
      }
      setOpen(open);
    }, pause);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    if (!isOpen) return;
    // The focus can be anywhere while the pointer holds the window open. Only the window closes, and the
    // list behind it does not hear the key.
    const close = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      clearTimeout(timer.current);
      setOpen(false);
    };
    window.addEventListener('keydown', close, true);
    return () => window.removeEventListener('keydown', close, true);
  }, [isOpen]);

  return (
    <>
      <a
        ref={link}
        className={styles.control}
        href={previewWithWords(file, words)}
        target="_blank"
        rel="noopener noreferrer"
        aria-label={text('preview-open', { title })}
        // A finger that rests on it wants the menu of the browser.
        onPointerEnter={({ pointerType }) => pointerType !== 'touch' && change(true, opensAfter)}
        onPointerLeave={() => change(false, closesAfter)}
        onFocus={({ currentTarget }) => currentTarget.matches(':focus-visible') && change(true, opensAfter)}
        onBlur={() => change(false, closesAfter)}
        onClick={(event) => {
          event.stopPropagation();
          change(false, 0);
        }}
        // The row of a list has an action itself, and it must not see a press on the link.
        onPointerDown={(event) => event.stopPropagation()}
        onKeyDown={(event) => event.key === 'Enter' && event.stopPropagation()}
      >
        <PreviewIcon />
      </a>
      {isOpen && (
        <Popover
          isOpen
          isNonModal
          triggerRef={link}
          placement="end"
          offset={6}
          onOpenChange={setOpen}
          data-takes-escape
          className={`${styles.window} ${displayOf(file) === 'none' ? styles.short : ''}`}
        >
          <section
            className={styles.content}
            aria-label={text('preview-of', { title })}
            onPointerEnter={() => clearTimeout(timer.current)}
            onPointerLeave={() => change(false, closesAfter)}
            // React passes the events of the window on to the row, although it is not inside of it.
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => event.stopPropagation()}
          >
            <p className={styles.title}>
              <UserText>{title}</UserText>
            </p>
            <Boundary
              key={keyOf(file)}
              fallback={<FileFailure file={file} error={new UnreadableFile()} onRetry={() => {}} />}
            >
              <FileView file={file} words={words} isSmall />
            </Boundary>
          </section>
        </Popover>
      )}
    </>
  );
}

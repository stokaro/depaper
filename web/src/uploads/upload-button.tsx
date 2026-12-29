import { useRef, useSyncExternalStore } from 'react';
import { Button, VisuallyHidden } from 'react-aria-components';
import { may } from '../pages/table.ts';
import { AlarmIcon, UploadIcon } from '../parts/start-icons.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { isFinished } from './store.ts';
import styles from './upload-button.module.css';

/** The button that adds files, and the one that shows how many of them are on their way. */
export function UploadControls({ isOpen, onOpen }: { isOpen: boolean; onOpen: (isOpen: boolean) => void }) {
  const { text } = useLanguage();
  const { uploads } = useApp();
  const mayAdd = may(useMyself(), 'add_document');
  const chooser = useRef<HTMLInputElement>(null);
  const list = useSyncExternalStore(uploads.subscribe, uploads.current);
  const open = list.filter((upload) => !isFinished(upload)).length;
  const failed = list.filter(({ step }) => step === 'failed').length;
  return (
    <>
      {list.length > 0 && (
        <Button
          id="uploads-button"
          className={styles.progress ?? ''}
          aria-expanded={isOpen}
          onPress={() => onOpen(!isOpen)}
        >
          {failed > 0 && (
            <>
              <AlarmIcon />
              <VisuallyHidden>{text('uploads-failed', { count: failed })}</VisuallyHidden>
            </>
          )}
          {open > 0 ? text('uploads-open', { count: open }) : text('uploads-finished')}
        </Button>
      )}
      {mayAdd && (
        <>
          <input
            ref={chooser}
            type="file"
            hidden
            multiple
            onChange={({ currentTarget }) => {
              if (currentTarget.files) uploads.add([...currentTarget.files]);
              // The next selection can include the same file.
              currentTarget.value = '';
            }}
          />
          <Button
            className={styles.add ?? ''}
            data-tour="upload"
            aria-label={text('upload-files')}
            onPress={() => chooser.current?.click()}
          >
            <UploadIcon />
            <span>{text('upload')}</span>
          </Button>
        </>
      )}
    </>
  );
}

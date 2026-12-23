import { useSyncExternalStore } from 'react';
import { Button, FileTrigger, VisuallyHidden } from 'react-aria-components';
import { may } from '../pages/table.ts';
import { AlarmIcon, UploadIcon } from '../parts/icons.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { isFinished } from './store.ts';
import styles from './upload-button.module.css';

/** The button that adds files, and the one that shows how many of them are on their way. */
export function UploadControls({ isOpen, onOpen }: { isOpen: boolean; onOpen: (isOpen: boolean) => void }) {
  const { text } = useLanguage();
  const { uploads } = useApp();
  const mayAdd = may(useMyself(), 'add_document');
  const list = useSyncExternalStore(uploads.subscribe, uploads.current);
  const open = list.filter((upload) => !isFinished(upload)).length;
  const failed = list.filter(({ step }) => step === 'failed' || step === 'unknown').length;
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
        <FileTrigger allowsMultiple onSelect={(files) => files && uploads.add([...files])}>
          <Button className={styles.add ?? ''} aria-label={text('upload-files')}>
            <UploadIcon />
            <span>{text('upload')}</span>
          </Button>
        </FileTrigger>
      )}
    </>
  );
}

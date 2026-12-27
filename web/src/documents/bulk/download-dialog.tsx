import { useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState } from 'react';
import { myselfQuery } from '../../api/queries.ts';
import { ActionButton } from '../../parts/button.tsx';
import { CheckField } from '../../parts/check-field.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { Failure } from '../../parts/message.tsx';
import { SelectField } from '../../parts/select-field.tsx';
import { useLanguage } from '../../text/language.tsx';
import { type Download, wantedFiles } from './download.ts';

const fileTexts = {
  archive: 'zip-archive',
  originals: 'zip-originals',
  both: 'zip-both',
} as const;

/** Asks which files of the selected documents the user wants. */
export function DownloadDialog({
  count,
  isReady,
  refusal,
  isOpen,
  onSend,
  onClose,
  onFocusLost,
}: {
  count: number;
  isReady: boolean;
  refusal: string | undefined;
  isOpen: boolean;
  onSend: (download: Download) => void;
  onClose: () => void;
  onFocusLost: () => void;
}) {
  const { text } = useLanguage();
  const [files, setFiles] = useState<Download['files']>('archive');
  const [hasFolders, setHasFolders] = useState(false);
  const queries = useQueryClient();
  const [error, setError] = useState<unknown>();
  const [isBusy, setBusy] = useState(false);
  const readyCount = isOpen && isReady && !refusal ? count : 0;
  // The list can change or the day can end during the session check. A new
  // selection needs its own confirmation.
  const pending = useRef(false);
  useLayoutEffect(() => {
    if (!readyCount) pending.current = false;
    return () => {
      pending.current = false;
    };
  }, [readyCount]);
  /**
   * The page learns little about a form that fails, and nothing in some browsers. So a usual request goes first. It
   * shows here that the server is away or that the session is over.
   */
  const send = async () => {
    if (!readyCount || pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(undefined);
    try {
      await queries.fetchQuery({ ...myselfQuery, staleTime: 0, retry: false });
      if (pending.current) onSend({ files, hasFolders });
    } catch (reason) {
      setError(reason);
    } finally {
      pending.current = false;
      setBusy(false);
    }
  };
  return (
    <Dialog
      isForm
      title={text('zip-question', { count })}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main isDisabled={isBusy || !readyCount} onPress={() => void send()}>
            {text('zip-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <p>{text('zip-help')}</p>
      <SelectField
        label={text('zip-files')}
        isReadOnly={isBusy}
        hint={files === 'archive' ? text('zip-archive-help') : undefined}
        value={files}
        onChange={setFiles}
        groups={[
          {
            title: text('zip-files'),
            options: wantedFiles.map((id) => ({ id, label: text(fileTexts[id]) })),
          },
        ]}
      />
      <CheckField
        label={text('zip-folders')}
        isReadOnly={isBusy}
        hint={text('zip-folders-help')}
        value={hasFolders}
        onChange={setHasFolders}
      />
      {refusal && <p role="alert">{refusal}</p>}
      {error != null && <Failure error={error} />}
    </Dialog>
  );
}

import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { FileTrigger } from 'react-aria-components';
import { documentQuery } from '../api/start-queries.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { UserText } from '../parts/user-text.tsx';
import { useApp } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { chooseVersion, openDocument } from './open/list.ts';
import { afterSave } from './open/updates.ts';

/** The upload queue keeps the file if the reader leaves this page. */
export function UploadVersion({ id, onClose }: { id: number; onClose: () => void }) {
  const { text } = useLanguage();
  const { uploads } = useApp();
  const queries = useQueryClient();
  const [file, setFile] = useState<File>();
  const [label, setLabel] = useState('');
  function submit() {
    if (!file) return;
    const before = openDocument(id)?.version;
    uploads.add([file], { document: id, label: label.trim() }, () => {
      afterSave(id, () => {
        // Keep a deliberate selection made during the upload. A pending text correction
        // has its own file and stays there even when the page follows new uploads again.
        if (before !== undefined && before === openDocument(id)?.version) chooseVersion(id, undefined);
        void queries.invalidateQueries({ queryKey: documentQuery(id).queryKey });
      });
    });
    onClose();
  }
  return (
    <Dialog
      isOpen
      title={text('file-upload')}
      onClose={onClose}
      actions={
        <>
          <ActionButton main isDisabled={!file} onPress={submit}>
            {text('upload')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <p>{text('file-upload-help')}</p>
      <FileTrigger
        onSelect={(files) => {
          if (files?.[0]) setFile(files[0]);
        }}
      >
        <ActionButton autoFocus>{text('file-choose')}</ActionButton>
      </FileTrigger>
      {file && (
        <p>
          <UserText>{file.name}</UserText>
        </p>
      )}
      <TextInputField label={text('file-upload-name')} value={label} onChange={setLabel} />
    </Dialog>
  );
}

import { useState } from 'react';
import { may } from '../pages/table.ts';
import { IconButton } from '../parts/button.tsx';
import { NoteIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';

const load = async () => (await import('./chat.tsx')).Chat;

export function AskButton() {
  const { text } = useLanguage();
  const [open, setOpen] = useState(false);
  const myself = useMyself();
  if (myself.settings.ai_enabled !== true || !may(myself, 'view_document')) return null;
  return (
    <>
      <IconButton
        label={text('chat-title')}
        icon={<NoteIcon />}
        onPress={() => setOpen(true)}
        aria-haspopup="dialog"
      />
      <LaterDialog load={load} isOpen={open} onClose={() => setOpen(false)} />
    </>
  );
}

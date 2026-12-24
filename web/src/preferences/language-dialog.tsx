import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { LanguageFields } from './language-fields.tsx';
import { useSaveOnTheSide } from './save.ts';

/** The choice of the language, until the page for the settings has it too (#163). */
export function LanguageDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
  const formats = useFormats();
  const [now] = useState(Date.now);
  const values = {
    language: usePreference('language'),
    'date_display.date_locale': usePreference('date_display.date_locale'),
    'date_display.date_format': usePreference('date_display.date_format'),
  };
  return (
    <Dialog
      title={text('language-and-dates')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <ActionButton main onPress={onClose}>
          {text('close')}
        </ActionButton>
      }
    >
      <LanguageFields values={values} onChange={save} />
      <p>
        {text('format-examples', {
          date: formats.dayOf(now),
          time: formats.time(now),
          number: formats.number(12345.6),
          size: formats.fileSize(1024 ** 2 * 1.5),
        })}
      </p>
    </Dialog>
  );
}

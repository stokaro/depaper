import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { LanguageFields } from './language-fields.tsx';
import { useSaveOnTheSide } from './save.ts';

/**
 * The same choice as on the settings page, in the user menu. It is there for a user without the right to open
 * the settings too, and its sign shows the way to somebody who cannot read the present language.
 */
export function LanguageDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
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
    </Dialog>
  );
}

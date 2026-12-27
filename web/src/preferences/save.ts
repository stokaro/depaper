import { requestDetails } from '../api/failure.ts';
import { notify } from '../notices/store.ts';
import { useFailureText } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import type { PreferenceChanges } from './table.ts';

/** Saves a change that happens on the side, for example a folded group. */
export function useSaveOnTheSide(): (changes: PreferenceChanges) => void {
  const { preferences } = useApp();
  const { text } = useLanguage();
  const failureText = useFailureText();
  return (changes) => {
    preferences.change(changes).catch((error) => {
      notify({
        kind: 'alarm',
        text: text('preference-not-saved'),
        details: requestDetails(error, failureText(error)),
      });
    });
  };
}

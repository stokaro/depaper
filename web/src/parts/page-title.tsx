import { useAppearance } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';

/** Fluent puts invisible marks around names. Some systems show them as boxes in the title of a tab. */
const plain = (text: string) => text.replace(/[\u2066-\u2069]/g, '');

/** Sets the title of the browser tab: the page, and the name of the installation. */
export function PageTitle({ page }: { page: string }) {
  const { text } = useLanguage();
  const { title } = useAppearance();
  return <title>{plain(text('tab-title', { page, archive: title ?? 'Depaper' }))}</title>;
}

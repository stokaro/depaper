import { useLanguage } from '../text/language.tsx';

/** Sets the title of the browser tab. */
export function PageTitle({ page }: { page: string }) {
  const { text } = useLanguage();
  // Browser tabs show the invisible direction marks of Fluent as boxes on some systems.
  return <title>{text('page-title', { page }).replace(/[\u2066-\u2069]/g, '')}</title>;
}

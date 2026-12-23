import { useLanguage } from '../text/language.tsx';

/** The class is in base.css, because index.html shows the same text before any script. */
export function Loading() {
  const { text } = useLanguage();
  return (
    <p className="loading" role="status">
      {text('loading')}
    </p>
  );
}

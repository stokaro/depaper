import { createContext, type ReactNode, useContext, useSyncExternalStore } from 'react';
import { I18nProvider } from 'react-aria-components';
import { createLanguage, type Language } from './catalog.ts';
import type { LanguageStore } from './store.ts';

const LanguageContext = createContext<Language>(createLanguage('en-us'));

export function LanguageProvider({ store, children }: { store: LanguageStore; children: ReactNode }) {
  const language = useSyncExternalStore(store.subscribe, store.current);
  return (
    <LanguageContext value={language}>
      <I18nProvider locale={language.locale}>{children}</I18nProvider>
    </LanguageContext>
  );
}

export function useLanguage(): Language {
  return useContext(LanguageContext);
}

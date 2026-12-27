/** What the build makes of the files in locales/, see vite.config.ts. */
declare module 'virtual:texts' {
  /** The English texts of the start, in the format of Fluent. */
  export const english: string;
  /** The languages with a catalog. A release does not have the test languages. */
  export const catalogs: readonly string[];
  /** For each catalog, how many percent of the texts are translated. */
  export const states: Readonly<Record<string, number>>;
  /** Stands in the address of the texts, because browsers keep them for a year. */
  export const version: string;
}

interface ImportMetaEnv {
  readonly VITE_LANGUAGE?: string;
}

declare module '@fontsource-variable/commissioner/wght.css';

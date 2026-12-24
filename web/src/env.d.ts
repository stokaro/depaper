declare module 'virtual:test-languages' {
  const catalogs: Record<string, string>;
  export default catalogs;
}

declare module 'virtual:language-states' {
  /** For each catalog, how many percent of the texts are translated. */
  const states: Record<string, number>;
  export default states;
}

interface ImportMetaEnv {
  readonly VITE_LANGUAGE?: string;
}

declare module '@fontsource-variable/commissioner/wght.css';

declare module 'virtual:test-languages' {
  const catalogs: Record<string, string>;
  export default catalogs;
}

interface ImportMetaEnv {
  readonly VITE_LANGUAGE?: string;
}

declare module '@fontsource-variable/commissioner/wght.css';

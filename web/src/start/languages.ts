/** The languages for the texts: the one that the user has chosen, then the one of the sign-in page, then the ones of the browser. */
export function wantedLanguages(
  chosen: string,
  cookie: string | undefined,
  browser: readonly string[],
): string[] {
  const known = [chosen, cookie].flatMap((code) => {
    try {
      return code ? Intl.getCanonicalLocales(code) : [];
    } catch {
      return [];
    }
  });
  return [...known, ...browser];
}

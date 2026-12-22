const formats = new Map<string, Intl.DateTimeFormat>();

/** Shows a date without a time zone, so that it never moves by a day. */
export function formatDate(date: string, language: string): string {
  let format = formats.get(language);
  if (!format) {
    format = new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeZone: 'UTC' });
    formats.set(language, format);
  }
  return format.format(new Date(`${date}T00:00:00Z`));
}

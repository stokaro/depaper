/** Every program that can write to the archive can store an address. These schemes run nothing. */
const schemes = ['http:', 'https:', 'mailto:', 'tel:'];

/**
 * The address for a link, or nothing if it must stay a text. The browser decides what the scheme is, because
 * it also leaves out signs: ` java\nscript:` would run a script.
 */
export function safeLink(text: string): string | undefined {
  try {
    const { protocol, href } = new URL(text);
    return schemes.includes(protocol) ? href : undefined;
  } catch {
    return undefined;
  }
}

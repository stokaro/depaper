function read(text: string, schemes: readonly string[]): URL | undefined {
  try {
    const address = new URL(text);
    return schemes.includes(address.protocol) ? address : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The address for a link, or nothing if it must stay a text. The browser decides what the scheme is, because
 * it also leaves out signs: ` java\nscript:` would run a script. Every program that can write to the archive
 * can store an address. These schemes run nothing.
 */
export const safeLink = (text: string): string | undefined =>
  read(text, ['http:', 'https:', 'mailto:', 'tel:'])?.href;

/**
 * The same for an address in the middle of something that the user only reads, such as a note or a barcode. One
 * with a user name stays a text, because it seems to lead to another place: `https://bank.example@evil.example/`.
 */
export function foreignLink(text: string, schemes = ['http:', 'https:']): URL | undefined {
  const address = read(text, schemes);
  return address?.username || address?.password ? undefined : address;
}

/** Without signs that nobody can see. One of them can turn the direction of the words behind it. */
function decoded(address: string): string {
  try {
    return decodeURI(address).replace(/[\p{C}\p{Z}]/gu, encodeURIComponent);
  } catch {
    return address;
  }
}

/**
 * The address as people read it, with everything that it does. The names of a server and of a person stay as
 * the browser uses them, so nobody can imitate one. A link to an email address can also fill in the mail and
 * name more people who get it.
 */
export function readableAddress({ protocol, pathname, search, hash, href }: URL): string {
  return protocol === 'mailto:' ? pathname + decoded(search + hash) : decoded(href);
}

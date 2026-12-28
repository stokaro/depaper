/**
 * Puts a text into the clipboard. Browsers offer the clipboard only to pages
 * with HTTPS, and many archives run in a home network without it.
 */
export async function copyText(text: string): Promise<void> {
  if (navigator.clipboard) return navigator.clipboard.writeText(text);
  const field = document.createElement('textarea');
  const focused = document.activeElement;
  field.value = text;
  field.readOnly = true;
  document.body.append(field);
  field.select();
  const isCopied = document.execCommand('copy');
  field.remove();
  if (focused instanceof HTMLElement) focused.focus();
  if (!isCopied) throw new Error('The browser did not copy the text');
}

/**
 * The same for a text that the page has to ask for first. Safari lets a page copy only while it handles the press,
 * so the clipboard gets the promise and not the text.
 */
export async function copyLater(text: Promise<string>): Promise<void> {
  if (!navigator.clipboard?.write || typeof ClipboardItem === 'undefined') return copyText(await text);
  const content = text.then((found) => new Blob([found], { type: 'text/plain' }));
  await navigator.clipboard.write([new ClipboardItem({ 'text/plain': content })]);
}

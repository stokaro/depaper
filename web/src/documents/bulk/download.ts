import { apiAddress, markDownload, readCookie } from '../../address.ts';
import { RequestError } from '../../api/client.ts';
import { documentsOf, type Target } from './request.ts';

/** Which files of each document come. */
export const wantedFiles = ['archive', 'originals', 'both'] as const;

export interface Download {
  files: (typeof wantedFiles)[number];
  /** Uses the folders and names of the archive. */
  hasFolders: boolean;
}

/** The fields of the form. A list is a field for each entry. */
export function fieldsOf(
  target: Pick<Target, 'chosen' | 'filters'>,
  { files, hasFolders }: Download,
): [name: string, value: string][] {
  const fields = { ...documentsOf(target), content: files, follow_formatting: hasFolders };
  return Object.entries(fields).flatMap(([name, value]) => {
    if (Array.isArray(value)) return value.map((one): [string, string] => [name, String(one)]);
    return [[name, typeof value === 'object' ? JSON.stringify(value) : String(value)]];
  });
}

/** The words of the server in the frame. A page of the browser, for example without a connection, has none. */
function reasonIn({ contentDocument: page }: HTMLIFrameElement): string | undefined {
  try {
    const { reasons } = new RequestError(undefined, JSON.parse(page?.body.textContent ?? ''));
    return Object.values(reasons).join('\n') || undefined;
  } catch {
    return undefined;
  }
}

/**
 * Lets the browser save the files as one ZIP file. A script would need the whole file in the memory, and that can be
 * some GB. So this sends a form into a frame that nobody sees. A file does not appear there, but an error does.
 */
export function saveFiles(
  target: Pick<Target, 'chosen' | 'filters'>,
  download: Download,
  onError: (reason: string | undefined) => void,
): void {
  const id = Array.from(crypto.getRandomValues(new Uint8Array(16)), (n) =>
    n.toString(16).padStart(2, '0'),
  ).join('');
  const frame = document.createElement('iframe');
  frame.name = `download-${id}`;
  frame.hidden = true;
  const form = document.createElement('form');
  form.method = 'post';
  form.action = apiAddress(`/api/documents/bulk_download/?download_id=${id}`);
  form.target = frame.name;
  form.hidden = true;
  // Without a script, the browser sends no header of ours.
  const token: [string, string] = ['csrfmiddlewaretoken', readCookie('csrftoken') ?? ''];
  for (const [name, value] of [token, ...fieldsOf(target, download)]) {
    const field = document.createElement('input');
    field.type = 'hidden';
    field.name = name;
    field.value = value;
    form.append(field);
  }
  document.body.append(frame, form);
  // An attachment has no load event. Clearing the marker works even if the
  // browser suspends the tab while the server is packing a large selection.
  markDownload(id, true);
  const interval = 500;
  const watch = window.setInterval(() => {
    if (!readCookie(`depaper_download_${id}`)) {
      window.clearInterval(watch);
      // The response can start just before this check. Give the browser
      // a full interval to take the attachment out of the frame.
      window.setTimeout(() => frame.remove(), interval);
    }
  }, interval);
  frame.addEventListener('load', () => {
    // A new frame begins with an empty page.
    if (frame.contentDocument?.URL === 'about:blank') return;
    window.clearInterval(watch);
    markDownload(id, false);
    const reason = reasonIn(frame);
    frame.remove();
    onError(reason);
  });
  form.submit();
  form.remove();
}

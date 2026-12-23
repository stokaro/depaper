import styles from './print-area.module.css';

/**
 * One sheet of paper with one picture. A page of a PDF has a real size, in points. It gets smaller if the paper
 * is, but not larger. A picture without a size fills the paper.
 */
export function sheetWith(address: string, width?: number): HTMLElement {
  const sheet = document.createElement('div');
  sheet.className = `${styles.sheet} ${width ? '' : styles.picture}`;
  const picture = document.createElement('img');
  picture.src = address;
  picture.alt = '';
  if (width) picture.style.width = `${width}pt`;
  sheet.append(picture);
  return sheet;
}

/** Removes what the last printing has left. */
let clean = () => {};

/** The time in which a browser that does not wait has read the pages, if the user does nothing. */
const longestDialog = 10 * 60_000;

const isLoaded = (picture: HTMLImageElement) =>
  new Promise<void>((resolve, reject) => {
    picture.onload = () => resolve();
    picture.onerror = () => reject(new Error('The picture cannot be shown'));
  });

interface Print {
  content: HTMLElement[];
  /** The paper lies on its long side. The pictures know it once they are loaded. */
  isWide: (pictures: HTMLImageElement[]) => boolean;
  /** Gives the memory of the pictures back. */
  free?: () => void;
}

/**
 * Puts the content into a part of the page that only the printer sees, and opens the print dialog. It works
 * without a frame, so it is the same in all browsers, and the policy needs no exception.
 */
export async function printContent({ content, isWide, free }: Print): Promise<void> {
  clean();
  const area = document.createElement('div');
  area.className = styles.area ?? '';
  area.append(...content);
  const pictures = [...area.querySelectorAll('img')];
  const loaded = Promise.all(pictures.map(isLoaded));
  document.body.append(area);
  document.documentElement.classList.add(styles.printing ?? '');
  // Safari goes on while its dialog is open, and on a phone it reads the pages again for another paper.
  // So the pages stay until the user does something in the page.
  const events = ['pointerdown', 'keydown'];
  const remove = () => {
    clean = () => {};
    clearTimeout(timer);
    for (const name of events) window.removeEventListener(name, remove, true);
    document.documentElement.classList.remove(styles.printing ?? '');
    area.remove();
    free?.();
  };
  const timer = setTimeout(remove, longestDialog);
  clean = remove;
  try {
    await loaded;
  } catch (error) {
    remove();
    throw error;
  }
  area.classList.toggle(styles.wide ?? '', isWide(pictures));
  for (const name of events) window.addEventListener(name, remove, true);
  window.print();
}

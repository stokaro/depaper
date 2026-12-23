/** Where the user was in the list, so that going back shows the same place again. */

let opened: number | undefined;
const scrolled = new Map<string, number[]>();

/** The page of a document calls this. After "next", it is another document than the one of the click. */
export function noteOpened(id: number): void {
  opened = id;
}

/** The document that the user comes back from. React can begin a page twice, so reading must not change it. */
export const lastOpened = (): number | undefined => opened;

/** The list has shown it, and the next visit begins at the top. */
export function forgetOpened(): void {
  opened = undefined;
}

/** Depending on the window, the list scrolls in its own area or with the page. */
const scrollers = (area: HTMLElement) => [area, document.getElementById('content')];

export function noteScroll(list: string, area: HTMLElement): void {
  scrolled.set(
    list,
    scrollers(area).map((element) => element?.scrollTop ?? 0),
  );
}

export function restoreScroll(list: string, area: HTMLElement): void {
  const tops = scrolled.get(list) ?? [];
  scrollers(area).forEach((element, index) => {
    if (element) element.scrollTop = tops[index] ?? 0;
  });
}

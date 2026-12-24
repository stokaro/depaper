import type { Page } from '@playwright/test';
import { violations } from './violations.ts';

/** The rules of docs/accessibility.md that the checker for WCAG does not know. */

/** The invisible marks that Fluent puts around inserted values. */
const plain = (text: string) => text.replace(/[\u2066-\u2069]/g, '');

declare const isClipped: (element: Element | null) => boolean;

/** Runs a function in the page. It can ask whether an element is only there for screen readers. */
async function evaluate<Result>(page: Page, look: () => Result): Promise<Awaited<Result>> {
  await page.evaluate(() => {
    const isHidden = (element: Element | null): boolean =>
      !!element && (getComputedStyle(element).clipPath !== 'none' || isHidden(element.parentElement));
    Object.assign(globalThis, { isClipped: isHidden });
  });
  return page.evaluate(look) as Promise<Awaited<Result>>;
}

/** Lets the next Tab lead to the first control, also when the page has given the focus to a field. */
export const startAtTop = (page: Page): Promise<void> =>
  page.evaluate(() => {
    document.body.tabIndex = -1;
    document.body.focus();
    document.body.removeAttribute('tabindex');
  });

/** Parts of a page whose name belongs to the name of the controls in it. A row does not count. */
const named = /^(?:dialog|alertdialog|region|group|navigation|menu|form|search|toolbar)$/;
const control = /^(?:button|link|checkbox|textbox|searchbox|combobox)$/;

/**
 * Controls with the same name that do different things. Two links with one address are the same thing twice, and
 * so are the buttons that filter a list by one name: they say with `aria-pressed` that they switch something.
 */
async function sameNames(page: Page): Promise<string[]> {
  const switches = await page.locator('button[aria-pressed]').allTextContents();
  // React Aria has a hidden button at the start and at the end of each open list.
  const harmless = new Set([...switches.map((name) => plain(name).trim()), 'Dismiss']);
  const lines = plain(await page.locator('body').ariaSnapshot()).split('\n');
  const seen = new Map<string, Set<string>>();
  const around: { depth: number; name: string }[] = [];
  lines.forEach((line, index) => {
    const [, space = '', role = '', name = ''] = /^(\s*)- ([a-z]+)(?: "(.*?)")?(?: \[|:|$)/.exec(line) ?? [];
    if (!role) return;
    while ((around.at(-1)?.depth ?? -1) >= space.length) around.pop();
    if (named.test(role) && name) around.push({ depth: space.length, name });
    if (!control.test(role) || (role === 'button' && harmless.has(name))) return;
    const address = role === 'link' ? (/\/url: (.*)/.exec(lines[index + 1] ?? '')?.[1] ?? '') : String(index);
    const key = [...around.map((part) => part.name), `${role} "${name}"`].join(' > ');
    seen.set(key, (seen.get(key) ?? new Set()).add(address));
  });
  return [...seen].flatMap(([key, places]) => (places.size > 1 ? [`${places.size} times: ${key}`] : []));
}

/**
 * Controls that are too small to hit: less than 24 pixels, and another one is so near that both circles of 24
 * pixels touch. A link in a sentence may be smaller (WCAG 2.5.8).
 */
const smallTargets = (page: Page): Promise<string[]> =>
  evaluate(page, () => {
    const least = 24;
    const controls = 'a[href], button, input, select, textarea, summary, [role=option], [role=menuitem]';
    const targets = [...document.querySelectorAll<HTMLElement>(controls)]
      // The label is the target of a check box, and React Aria hides the input itself.
      .map((element) =>
        element.matches('label input') ? (element.closest('label') as HTMLElement) : element,
      )
      .filter((element) => element.checkVisibility({ visibilityProperty: true, opacityProperty: true }))
      .filter((element) => !element.closest('[inert], [aria-hidden=true]'))
      .filter((element) => !isClipped(element))
      .map((element) => ({ element, box: element.getBoundingClientRect() }))
      .filter(({ box }) => box.width > 1 && box.height > 1);
    const middle = ({ x, y, width, height }: DOMRect) => ({ x: x + width / 2, y: y + height / 2 });
    const describe = ({ element, box }: (typeof targets)[number]) =>
      `${Math.round(box.width)}×${Math.round(box.height)}: ${element.outerHTML.slice(0, 140)}`;
    // The main button of a page has 44 pixels for a finger.
    const isForFinger = matchMedia('(pointer: coarse)').matches;
    const main = targets.filter(
      ({ element, box }) => isForFinger && element.matches('[class*=_main_]') && box.height < 43.5,
    );
    const small = targets
      .filter(({ box }) => box.width < least - 0.5 || box.height < least - 0.5)
      .filter(({ element }) => !(element.matches('a') && element.closest('p')))
      .filter(({ element, box }) => {
        const { x, y } = middle(box);
        return targets.some((other) => {
          if (other.element === element || other.element.contains(element)) return false;
          const { left, right, top, bottom } = other.box;
          const distance = Math.hypot(Math.max(left - x, 0, x - right), Math.max(top - y, 0, y - bottom));
          return distance < least / 2;
        });
      });
    return [...main, ...small].map(describe);
  });

/** Everything that is wrong with what the page shows now. */
export async function problems(page: Page, accepted: string[] = []): Promise<string[]> {
  const found = await violations(page, accepted);
  return [...found, ...(await sameNames(page)), ...(await smallTargets(page))];
}

/** Parts that are wider than the window. A wide table scrolls in its own area. */
export const tooWide = (page: Page): Promise<string[]> =>
  evaluate(page, () =>
    [document.documentElement, ...document.querySelectorAll('header, main, main *, [role=dialog] *')]
      .filter((element) => {
        const { left, right, width } = element.getBoundingClientRect();
        return width > 0 && (right > innerWidth + 1 || left < -1);
      })
      .filter((element) => !element.closest('table') && !isClipped(element))
      .map((element) => element.outerHTML.slice(0, 140)),
  );

/** Texts of the interface that do not fit into their place. Only a name that a user has typed may end in dots. */
export const cutTexts = (page: Page): Promise<string[]> =>
  evaluate(page, () =>
    [...document.querySelectorAll<HTMLElement>('body *')]
      .filter((element) => element.checkVisibility() && !isClipped(element))
      .filter((element) =>
        [...element.childNodes].some(
          (node) => node.nodeType === 3 && /[^\x20-\x7e]{2}/.test(node.nodeValue ?? ''),
        ),
      )
      .filter((element) => getComputedStyle(element).overflowX !== 'visible')
      .filter((element) => element.scrollWidth > element.clientWidth + 1)
      .map((element) => `${element.textContent}: ${element.outerHTML.slice(0, 100)}`),
  );

/**
 * Texts that are not in the catalog, on a page in the language en-XA. Its texts have no plain letters. What a
 * user has written has `dir="auto"` or `<bdi>`, and what is the same in all languages has `translate="no"`.
 */
export const unmarkedTexts = (page: Page): Promise<string[]> =>
  page.evaluate(() => {
    const isPlain = (text: string) => /[a-z]{3}/i.test(text) && !/[\u00c0-\u1fff]/.test(text);
    const isDate = (text: string) =>
      /^[^a-z]*[A-Z][a-z]{2} \d{1,2}(?:, \d{4})?[^a-z]*(?:[AP]M)?\W*$/.test(text);
    const own = 'bdi, [dir=auto], [translate=no], [lang], kbd, .textLayer, script, style, template';
    const found: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const text = walker.currentNode.nodeValue?.trim() ?? '';
      const parent = walker.currentNode.parentElement;
      if (isPlain(text) && !isDate(text) && !parent?.closest(own))
        found.push(`${text}: ${parent?.outerHTML.slice(0, 120)}`);
    }
    for (const element of document.querySelectorAll('[aria-label], [title], [placeholder], [alt]')) {
      for (const name of ['aria-label', 'title', 'placeholder', 'alt']) {
        const text = element.getAttribute(name) ?? '';
        if (isPlain(text) && !isDate(text) && !element.closest(own)) found.push(`${name}="${text}"`);
      }
    }
    return found;
  });

/**
 * Goes through the page with Tab. Returns the controls that have the focus and do not show it, or that lie
 * behind something else.
 */
export async function hiddenFocus(page: Page, steps = 80): Promise<string[]> {
  const found: string[] = [];
  await startAtTop(page);
  for (let step = 0; step < steps; step += 1) {
    await page.keyboard.press('Tab');
    const state = await page.evaluate(() => {
      const { activeElement: element } = document;
      if (!element || element === document.body) return 'end';
      const isMarked = (one: Element) => {
        const { outlineStyle, outlineWidth, boxShadow } = getComputedStyle(one);
        return (outlineStyle !== 'none' && Number.parseFloat(outlineWidth) >= 1) || boxShadow !== 'none';
      };
      const label = element.closest('label');
      const near = [element, ...(label ? [label, ...label.children] : []), element.parentElement].filter(
        (one) => !!one,
      );
      const shown = label ?? element;
      const { x, y, width, height } = shown.getBoundingClientRect();
      const top = document.elementFromPoint(x + Math.min(width / 2, 8), y + height / 2);
      const isBehind = !top || !(shown.contains(top) || top.contains(shown));
      const what = element.outerHTML.slice(0, 140);
      if (!near.some(isMarked)) return `not marked: ${what}`;
      return isBehind ? `behind something: ${what}` : '';
    });
    if (state === 'end') break;
    if (state) found.push(state);
  }
  return found;
}

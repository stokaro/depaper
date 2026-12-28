import { expect, type Page } from '@playwright/test';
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
    // A line has quotes if the name has a colon.
    const [, space = '', role = '', name = ''] =
      /^(\s*)- '?([a-z]+)(?: "(.*?)")?(?: \[|'?:|'?$)/.exec(line) ?? [];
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

/** Text fields that do not fill their box. A tap into the box beside the text would do nothing (#458). */
const lowFields = (page: Page): Promise<string[]> =>
  evaluate(page, () =>
    [...document.querySelectorAll<HTMLElement>('[class*=_input_] > input:not([type=color])')]
      .filter((element) => element.checkVisibility({ visibilityProperty: true, opacityProperty: true }))
      .filter((element) => !isClipped(element))
      .flatMap((element) => {
        const { height } = element.getBoundingClientRect();
        const box = element.parentElement?.getBoundingClientRect().height ?? 0;
        // Tags in front of the text can take several lines, and the text has one of them.
        return height >= 23.5 && (element.previousElementSibling || height > box - 4)
          ? []
          : [`${Math.round(height)} of ${Math.round(box)} pixels: ${element.outerHTML.slice(0, 140)}`];
      }),
  );

/**
 * Invisible parts that do not move with the area around them, because the area has no `position`. They stand far
 * below the window, and the whole page jumps there as soon as one of them gets the focus.
 */
const looseParts = (page: Page): Promise<string[]> =>
  evaluate(page, () => {
    const found = new Set<string>();
    for (const element of document.querySelectorAll<HTMLElement>('body *')) {
      if (getComputedStyle(element).position !== 'absolute' || !isClipped(element)) continue;
      if (!element.checkVisibility()) continue;
      let area = element.parentElement;
      while (area && !/auto|scroll/.test(getComputedStyle(area).overflowY)) area = area.parentElement;
      if (area && !area.contains(element.offsetParent))
        found.add(`does not scroll with ${area.outerHTML.slice(0, 80)}: ${element.outerHTML.slice(0, 80)}`);
    }
    return [...found];
  });

/** Everything that is wrong with what the page shows now. */
export async function problems(page: Page, accepted: string[] = []): Promise<string[]> {
  const found = await violations(page, accepted);
  return [
    ...found,
    ...(await sameNames(page)),
    ...(await smallTargets(page)),
    ...(await lowFields(page)),
    ...(await looseParts(page)),
  ];
}

/**
 * Parts that are wider than the window. A wide table scrolls in its own area, and so does the line of sections on
 * a phone. The line itself has to fit.
 */
export const tooWide = (page: Page): Promise<string[]> =>
  evaluate(page, () => {
    const isInLine = (element: Element) => {
      const line = element.parentElement?.closest('nav');
      return line && /auto|scroll/.test(getComputedStyle(line).overflowX);
    };
    return [document.documentElement, ...document.querySelectorAll('header, main, main *, [role=dialog] *')]
      .filter((element) => {
        const { left, right, width } = element.getBoundingClientRect();
        return width > 0 && (right > innerWidth + 1 || left < -1);
      })
      .filter((element) => !element.closest('table') && !isClipped(element) && !isInLine(element))
      .map((element) => element.outerHTML.slice(0, 140));
  });

/**
 * Texts of the interface that do not fit into their place, or into the place of a part around them. Only what
 * a user has written may end in dots. It is no fault when the user can scroll to the rest.
 */
export const cutTexts = (page: Page): Promise<string[]> =>
  evaluate(page, () => {
    const found = new Set<string>();
    const range = document.createRange();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const { currentNode: node } = walker;
      const { parentElement: parent } = node;
      if (!node.nodeValue?.trim() || !parent?.checkVisibility({ visibilityProperty: true })) continue;
      if (isClipped(parent) || parent.closest('bdi, [dir=auto], .textLayer')) continue;
      range.selectNodeContents(node);
      const lines = [...range.getClientRects()].filter(({ width, height }) => width > 0 && height > 0);
      let [canScrollX, canScrollY] = [false, false];
      for (let around: Element | null = parent; around; around = around.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(around);
        const { left, right, top, bottom } = around.getBoundingClientRect();
        canScrollX ||= /auto|scroll/.test(overflowX);
        canScrollY ||= /auto|scroll/.test(overflowY);
        const isCut = lines.some((line) => {
          // The box of a line is higher than its letters.
          const spare = line.height / 5;
          const isWider = line.left < left - 1 || line.right > right + 1;
          const isHigher = line.top < top - spare || line.bottom > bottom + spare;
          return (
            (isWider && !canScrollX && overflowX !== 'visible') ||
            (isHigher && !canScrollY && overflowY !== 'visible')
          );
        });
        if (isCut) found.add(`${node.nodeValue.trim()}: ${around.outerHTML.slice(0, 100)}`);
      }
    }
    return [...found];
  });

/**
 * Texts that are not in the catalog, on a page in the language en-XA. Its texts have no plain letters. What a
 * user has written has `dir="auto"` or `<bdi>`, and what is the same in all languages has `translate="no"`.
 * A part in another language has its own `lang`. `within` names the part of the page that counts.
 */
export const unmarkedTexts = (page: Page, within = 'body'): Promise<string[]> =>
  page.evaluate((selector) => {
    const area = document.querySelector(selector) ?? document.body;
    // React Aria brings its own texts, and it does not know this language. The browser has a name for it.
    const ofReactAria =
      /^(?:English \(Pseudo-Accents\)|Dismiss|Select|Suggestions|sortable column|Press Delete to remove tag\.|(?:Press (?:Alt \+ )?Enter|Click|Long press) to start dragging\.|.* (?:options? available|selected)\.)$/;
    const isForm = (text: string) => /^[YMD\W_~]+$/.test(text);
    const isPlain = (text: string) =>
      /[a-z]{3}/i.test(text) && !/[\u00c0-\u1fff]/.test(text) && !ofReactAria.test(text) && !isForm(text);
    const isDay = (text: string) =>
      /^[^a-z]*[A-Z][a-z]{2} \d{1,2}(?:, \d{4})?[^a-z]*(?:[AP]M)?\W*$/.test(text);
    // The browser writes these too, for example "4 minutes ago", and the exact time can follow.
    const isDate = (text: string) => {
      const exact = text.replace(/^\W*\d+ (?:second|minute|hour|day)s? ago\W*/, '');
      return !exact || isDay(exact);
    };
    // The page has a language too, so only a part of it counts.
    const own =
      'bdi, [dir=auto], [translate=no], body [lang], kbd, .textLayer, script, noscript, style, template, select';
    // An attribute cannot mark a name. But the name is also on the page, and marked there.
    const names = new Set(
      [...document.querySelectorAll('bdi, [dir=auto]')].map(({ textContent }) => textContent.trim()),
    );
    const isName = (text: string) => text.split(', ').every((one) => names.has(one));
    const found: string[] = [];
    const walker = document.createTreeWalker(area, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const text = walker.currentNode.nodeValue?.trim() ?? '';
      const parent = walker.currentNode.parentElement;
      if (isPlain(text) && !isDate(text) && !parent?.closest(own))
        found.push(`${text}: ${parent?.outerHTML.slice(0, 120)}`);
    }
    for (const element of area.querySelectorAll('[aria-label], [title], [placeholder], [alt]')) {
      for (const name of ['aria-label', 'title', 'placeholder', 'alt']) {
        const text = element.getAttribute(name) ?? '';
        if (isPlain(text) && !isDate(text) && !isName(text) && !element.closest(own))
          found.push(`${name}="${text}"`);
      }
    }
    return found;
  }, within);

/**
 * Changes the language of the open page, as if the user had done it in another tab. So a dialog can be opened
 * with its English names and then be looked at in every language.
 */
export async function showIn(page: Page, language: string): Promise<void> {
  const own = await page.evaluate(() => fetch('api/ui_settings/').then((answer) => answer.json()));
  const answer = own.settings ? own : await (await page.request.get('api/ui_settings/')).json();
  const json = { ...answer, settings: { ...answer.settings, language: language.toLowerCase() } };
  await page.route('**/api/ui_settings/', (route) => route.fulfill({ json }));
  await page.evaluate(() => {
    const { pathname } = new URL(document.baseURI);
    new BroadcastChannel(`depaper ${pathname}`).postMessage('preferences-changed');
  });
  await expect(page.locator('html')).toHaveAttribute('lang', language);
}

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

import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import type { Page } from '@playwright/test';

/** The rules of the IBM Equal Access checker for WCAG 2.2, level A and AA. */
const checker = readFileSync(
  createRequire(import.meta.url).resolve('accessibility-checker-engine/ace.js'),
  'utf8',
);

interface Finding {
  ruleId: string;
  message: string;
  snippet: string;
  value: [string, string];
}

/** Findings that every table with rows to choose has. */
const ofTables = [
  // React Aria makes the title the header of its row, so that a screen reader says it in every column. HTML wants
  // a `th` for that, and React Aria has a `td`. Browsers and screen readers go by the role.
  '^table_aria_descendants: .*<td [^>]*role="rowheader"',
  // The box of a row gets its name from `aria-labelledby`: "Select", and the title. Its label is only the place to
  // press.
  '^label_content_exists: .*_row_',
];

/**
 * Returns the certain violations. The checker also lists things that a person
 * has to look at. `accepted` has regular expressions for findings with a known reason.
 */
export async function violations(page: Page, accepted: string[] = []): Promise<string[]> {
  await page.evaluate(checker);
  return page.evaluate(
    async (acceptedFindings) => {
      // While something appears, its colors are not the ones that it has in the end. An animation begins only when
      // the browser draws, so that a list that has just opened has none yet. The bar of an import that runs has no end.
      // The timer of a focused or hovered popup waits for the user and cannot finish here.
      const drawn = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const moving = () =>
        document
          .getAnimations()
          .filter(
            ({ effect, playState }) =>
              playState === 'running' && effect?.getComputedTiming().endTime !== Infinity,
          );
      await drawn();
      for (let round = 0; round < 10 && moving().length > 0; round += 1) {
        await Promise.allSettled(moving().map(({ finished }) => finished));
        await drawn();
      }
      // Nobody can see or hear a template, but the checker stumbles over its content.
      // Each one comes back to its place, because React still needs it.
      const templates = [...document.querySelectorAll('template')].map((template) => {
        const place = document.createComment('');
        template.replaceWith(place);
        return { template, place };
      });
      const { ace } = globalThis as unknown as {
        ace: {
          Checker: new () => { check(page: Document, rules: string[]): Promise<{ results: Finding[] }> };
        };
      };
      const { results } = await new ace.Checker().check(document, ['WCAG_2_2']).finally(() => {
        for (const { template, place } of templates) place.replaceWith(template);
      });
      return results
        .filter(({ value: [kind, certainty] }) => kind === 'VIOLATION' && certainty === 'FAIL')
        .map(({ ruleId, message, snippet }) => `${ruleId}: ${message} ${snippet}`)
        .filter((finding) => !acceptedFindings.some((accepted) => new RegExp(accepted).test(finding)));
    },
    [...ofTables, ...accepted],
  );
}

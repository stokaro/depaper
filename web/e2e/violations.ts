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

/**
 * Returns the certain violations. The checker also lists things that a person
 * has to look at. `accepted` has regular expressions for findings with a known reason.
 */
export async function violations(page: Page, accepted: string[] = []): Promise<string[]> {
  await page.evaluate(checker);
  return page.evaluate(async (acceptedFindings) => {
    // While something appears, its colors are not the ones that it has in the end.
    // The bar of an import that runs has no end.
    const moving = document
      .getAnimations()
      .filter(({ effect }) => effect?.getComputedTiming().endTime !== Infinity);
    await Promise.allSettled(moving.map(({ finished }) => finished));
    // Nobody can see or hear a template, but the checker stumbles over its content.
    for (const template of document.querySelectorAll('template')) template.remove();
    const { ace } = globalThis as unknown as {
      ace: { Checker: new () => { check(page: Document, rules: string[]): Promise<{ results: Finding[] }> } };
    };
    const { results } = await new ace.Checker().check(document, ['WCAG_2_2']);
    return results
      .filter(({ value: [kind, certainty] }) => kind === 'VIOLATION' && certainty === 'FAIL')
      .map(({ ruleId, message, snippet }) => `${ruleId}: ${message} ${snippet}`)
      .filter((finding) => !acceptedFindings.some((accepted) => new RegExp(accepted).test(finding)));
  }, accepted);
}

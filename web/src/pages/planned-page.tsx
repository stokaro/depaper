import { issueAddress } from '../address.ts';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';
import { AttributeTabs, isAttributePart } from './attribute-tabs.tsx';
import type { Page as PageEntry } from './table.ts';

/** Stands at an address whose function does not exist yet. */
export function PlannedPage({ page }: { page: PageEntry & { planned: number } }) {
  const { text } = useLanguage();
  return (
    <Page title={text(page.name)}>
      {isAttributePart(page.path) && <AttributeTabs />}
      <p>{text('planned-page')}</p>
      <p>{text('planned-page-data')}</p>
      <p>
        <a href={issueAddress(page.planned)} target="_blank" rel="noreferrer">
          {text('planned-page-task', { number: String(page.planned) })}
        </a>
      </p>
    </Page>
  );
}

import { GridList, GridListItem } from 'react-aria-components';
import type { Document } from '../../api/client.ts';
import { usePreference } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { splitAtWords } from '../../viewer/words.ts';
import styles from './cards.module.css';
import { useList } from './context.tsx';
import { CustomFacts } from './custom.tsx';
import { Attribute, CardActions, Facts, Tags, Thumbnail, TitleLink, useTitle } from './parts.tsx';
import { hitOf, readPassage, relevance } from './passages.ts';
import type { FormProps } from './types.ts';

/** With a number of notes on the card, there is room for one tag less. */
const tagLimit = 7;
const textLength = 500;

function Heading({ document }: { document: Document }) {
  const { visible } = useList();
  return (
    <div className={styles.heading}>
      {visible.includes('correspondent') && (
        <span className={styles.correspondent}>
          <Attribute field="correspondent" id={document.correspondent} />
        </span>
      )}
      {visible.includes('title') && <TitleLink document={document} />}
    </div>
  );
}

function SmallCard({ document }: { document: Document }) {
  const { visible } = useList();
  const limit = visible.includes('note') && document.notes.length > 0 ? tagLimit - 1 : tagLimit;
  return (
    <>
      <div className={styles.picture}>
        <Thumbnail document={document} />
      </div>
      <div className={styles.body}>
        <Heading document={document} />
        {visible.includes('tag') && <Tags ids={document.tags} limit={limit} />}
        <Facts document={document}>
          <CustomFacts document={document} />
        </Facts>
      </div>
      <CardActions document={document} />
    </>
  );
}

function Passage({ html, label }: { html: string; label?: string }) {
  return (
    <p dir="auto" className={styles.text}>
      {label && <strong className={styles.source}>{label} </strong>}
      {readPassage(html).map(({ text, isMarked }, index) =>
        // biome-ignore lint/suspicious/noArrayIndexKey: the parts of a passage never move
        isMarked ? <mark key={index}>{text}</mark> : <span key={index}>{text}</span>,
      )}
    </p>
  );
}

const levels = { low: 'relevance-low', medium: 'relevance-medium', high: 'relevance-high' } as const;

function Relevance({ score }: { score: number }) {
  const { text } = useLanguage();
  const level = relevance(score);
  return (
    <span className={`${styles.relevance} ${styles[level]}`}>
      <span className={styles.bar} aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
      {text(levels[level])}
    </span>
  );
}

function LargeCard({ document }: { document: Document }) {
  const { text } = useLanguage();
  const { visible, words, filters } = useList();
  const hasNotes = usePreference('notes_enabled');
  const hit = hitOf(document);
  const inNote = hasNotes ? hit?.note_highlights : undefined;
  const start = document.content.trim().slice(0, textLength);
  return (
    <>
      <div className={styles.picture}>
        <Thumbnail document={document} />
      </div>
      <div className={styles.body}>
        <Heading document={document} />
        {hit?.highlights && <Passage html={hit.highlights} />}
        {inNote && <Passage html={inNote} label={text('in-note')} />}
        {!hit?.highlights && !inNote && start && (
          <p dir="auto" className={styles.text}>
            {/* The server marks only whole words, and a search can find a part of one. */}
            {splitAtWords(start, words).map(({ part, isFound, start: place }) =>
              isFound ? <mark key={place}>{part}</mark> : <span key={place}>{part}</span>,
            )}
            {document.content.trim().length > textLength && '…'}
          </p>
        )}
        {visible.includes('tag') && <Tags ids={document.tags} limit={Number.POSITIVE_INFINITY} />}
        <div className={styles.end}>
          <Facts document={document}>
            <CustomFacts document={document} />
          </Facts>
          {!filters.more_like_id && typeof hit?.score === 'number' && <Relevance score={hit.score} />}
          <CardActions document={document} />
        </div>
      </div>
    </>
  );
}

export function Item({
  document,
  isLarge,
  opened,
  refOf,
}: Partial<Pick<FormProps, 'opened' | 'refOf'>> & { document: Document; isLarge: boolean }) {
  const Card = isLarge ? LargeCard : SmallCard;
  return (
    <GridListItem
      ref={refOf?.(document.id)}
      id={document.id}
      textValue={useTitle(document)}
      className={`${styles.card} ${isLarge ? styles.large : styles.small}`}
      data-document={document.id}
      data-opened={document.id === opened || undefined}
    >
      <span className={styles.mark} aria-hidden="true" />
      <Card document={document} />
    </GridListItem>
  );
}

/** Cards in a grid, or large ones below each other. The arrows go from card to card, and Tab through one. */
export function DocumentCards({
  documents,
  isLarge,
  selected,
  onSelect,
  opened,
  refOf,
}: FormProps & { isLarge: boolean }) {
  const { text } = useLanguage();
  const list = useList();
  return (
    <GridList
      aria-label={text('title-documents')}
      className={isLarge ? styles.stack : styles.grid}
      layout={isLarge ? 'stack' : 'grid'}
      keyboardNavigationBehavior="tab"
      items={documents}
      dependencies={[list, isLarge, opened]}
      selectionMode="multiple"
      // The page decides what Escape does (#150).
      escapeKeyBehavior="none"
      selectedKeys={selected}
      onSelectionChange={onSelect}
    >
      {(document) => <Item document={document} isLarge={isLarge} opened={opened} refOf={refOf} />}
    </GridList>
  );
}

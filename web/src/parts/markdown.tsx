import { Children, createElement, type ReactNode, useMemo } from 'react';
import { useLanguage } from '../text/language.tsx';
import styles from './markdown.module.css';
import { type Block, type ListItem, readMarkdown } from './markdown-blocks.ts';
import type { Inline } from './markdown-inline.ts';

const wordsOf = (parts: readonly Inline[]): string =>
  parts
    .map((part) => ('parts' in part ? wordsOf(part.parts) : part.kind === 'break' ? ' ' : part.text))
    .join('');

/** The address as people read it. The name of the server stays as the browser uses it, so nobody can imitate one. */
function shown({ protocol, pathname, href }: URL): string {
  const address = protocol === 'mailto:' ? pathname : href;
  try {
    return decodeURI(address);
  } catch {
    return address;
  }
}

const bare = (address: string) => address.trim().toLowerCase().replace(/\/$/, '');

/** Words can say anything. So the target stands behind them if they are something else. */
function OutsideLink({ address, parts }: Extract<Inline, { kind: 'link' }>) {
  const target = shown(address);
  return (
    <a href={address.href} target="_blank" rel="noreferrer">
      {inline(parts)}
      {bare(wordsOf(parts)) !== bare(target) && (
        <>
          {' '}
          <bdi className={styles.target}>{`(${target})`}</bdi>
        </>
      )}
    </a>
  );
}

function one(part: Inline): ReactNode {
  switch (part.kind) {
    case 'text':
      return part.text;
    case 'break':
      return <br />;
    case 'code':
      return <code>{part.text}</code>;
    case 'strong':
      return <strong>{inline(part.parts)}</strong>;
    case 'emphasis':
      return <em>{inline(part.parts)}</em>;
    case 'deleted':
      return <del>{inline(part.parts)}</del>;
    case 'link':
      return <OutsideLink {...part} />;
  }
}

// The parts of a text have no names of their own. This gives them their places as keys.
const inline = (parts: readonly Inline[]) => Children.toArray(parts.map(one));
const all = (blocks: readonly Block[], level: number) =>
  Children.toArray(blocks.map((block) => drawBlock(block, level)));

function Item({ item: { blocks, isDone }, level }: { item: ListItem; level: number }) {
  const { text } = useLanguage();
  if (isDone === undefined) return <li>{all(blocks, level)}</li>;
  return (
    <li className={styles.task}>
      <span role="img" aria-label={text(isDone ? 'markdown-done' : 'markdown-open')}>
        {isDone ? '☑' : '☐'}
      </span>
      <div>{all(blocks, level)}</div>
    </li>
  );
}

function drawBlock(block: Block, level: number): ReactNode {
  switch (block.kind) {
    case 'paragraph':
      return <p dir="auto">{inline(block.parts)}</p>;
    case 'heading':
      return createElement(`h${Math.min(6, level + block.level)}`, { dir: 'auto' }, inline(block.parts));
    case 'code':
      return (
        <pre dir="ltr" translate="no">
          {block.text}
        </pre>
      );
    case 'quote':
      return <blockquote>{all(block.blocks, level)}</blockquote>;
    case 'rule':
      return <hr />;
    case 'list': {
      const items = Children.toArray(block.items.map((item) => <Item key={0} item={item} level={level} />));
      return block.start === undefined ? <ul>{items}</ul> : <ol start={block.start}>{items}</ol>;
    }
  }
}

/**
 * A text with Markdown that a user has written. Nothing in it can do anything: HTML stays a text, pictures are
 * links, and links lead only to the web or to an email address. `level` is the level of the heading above it.
 */
export function Markdown({ text, level }: { text: string; level: number }) {
  const blocks = useMemo(() => readMarkdown(text), [text]);
  return <div className={styles.markdown}>{all(blocks, level)}</div>;
}

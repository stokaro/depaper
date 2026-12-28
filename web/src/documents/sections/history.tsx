import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { api, body, type Document } from '../../api/client.ts';
import { ActionButton } from '../../parts/button.tsx';
import { Loading } from '../../parts/loading.tsx';
import { Failure } from '../../parts/message.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import type { Names } from '../names.ts';
import { type Entry, kindOf, linesOf } from './history-lines.ts';
import styles from './section.module.css';

export interface HistorySectionProps {
  document: Document;
  names: Names;
}

/** The answer has all entries, and thousands of them on the page would make it slow. */
const atOnce = 50;

/** Who changed what, the newest first. */
export function HistorySection({ document, names }: HistorySectionProps) {
  const { text } = useLanguage();
  const [count, setCount] = useState(atOnce);
  const { id, modified } = document;
  const { data, error, isFetching, refetch } = useQuery({
    // Each entry comes with a change of the document. Only a mail does not, so its dialog loads this again.
    queryKey: ['document-history', id, modified],
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/documents/{id}/history/', { params: { path: { id } }, signal })),
    placeholderData: keepPreviousData,
  });
  if (!data) {
    if (error && !isFetching) return <Failure error={error} onRetry={() => void refetch()} />;
    return <Loading />;
  }
  const left = data.length - count;
  return (
    <section className={styles.section} aria-label={text('section-history')}>
      {error && <Failure error={error} onRetry={() => void refetch()} />}
      {data.length === 0 && <p className={styles.soft}>{text('history-empty')}</p>}
      <ol className={styles.list}>
        {data.slice(0, count).map((entry) => (
          <EntryItem key={entry.id} entry={entry} names={names} versions={document.versions} />
        ))}
      </ol>
      {left > 0 && (
        <ActionButton onPress={() => setCount(count + atOnce)}>
          {text('history-more', { count: left })}
        </ActionButton>
      )}
    </section>
  );
}

function EntryItem({
  entry,
  names,
  versions,
}: {
  entry: Entry;
  names: Names;
  versions: Document['versions'];
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  const lines = linesOf(entry, { text, dates, names, versions });
  return (
    <li className={styles.entry}>
      <p className={styles.head}>
        <Actor actor={entry.actor} names={names} />
        <time className={styles.soft} dateTime={entry.timestamp}>
          {dates.time(entry.timestamp)}
        </time>
        <span className={styles.soft}>{text(kindOf(entry) as 'history-changed')}</span>
      </p>
      <dl className={styles.values}>
        {lines.map(({ name, value, before }) => (
          <div key={`${name} ${value}`}>
            <dt>
              <bdi>{name}</bdi>
            </dt>
            {value !== undefined && (
              <dd>
                <bdi>{value}</bdi>
              </dd>
            )}
            {before !== undefined && (
              <dd className={styles.soft}>{text('history-before', { value: before })}</dd>
            )}
          </div>
        ))}
      </dl>
    </li>
  );
}

function Actor({ actor, names }: { actor: Entry['actor']; names: Names }) {
  const { text } = useLanguage();
  if (!actor) return <span className={styles.name}>{text('history-by-nobody')}</span>;
  const name = names.owner?.get(actor.id)?.name || actor.username;
  if (!name) return <span className={styles.soft}>{text('person-unknown')}</span>;
  return <bdi className={styles.name}>{name}</bdi>;
}

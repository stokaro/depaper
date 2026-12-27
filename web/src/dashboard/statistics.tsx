import { useQuery } from '@tanstack/react-query';
import { type ReactNode, useState } from 'react';
import { Link } from 'react-router';
import { statisticsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { Failure } from '../parts/message.tsx';
import { useInSight } from '../parts/sight.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './dashboard-page.module.css';
import { sharesOf, typeName } from './shares.ts';

/** The kinds of labels with their pages. */
const kinds = [
  { name: 'title-tags', field: 'tag_count', path: 'tags', right: 'view_tag' },
  {
    name: 'title-correspondents',
    field: 'correspondent_count',
    path: 'correspondents',
    right: 'view_correspondent',
  },
  {
    name: 'title-document-types',
    field: 'document_type_count',
    path: 'documenttypes',
    right: 'view_documenttype',
  },
  {
    name: 'title-storage-paths',
    field: 'storage_path_count',
    path: 'storagepaths',
    right: 'view_storagepath',
  },
] as const;

/** A share below this one is not worth its digits. */
const smallest = 0.001;

type NumberName =
  | (typeof kinds)[number]['name']
  | 'filter-inbox'
  | 'title-documents'
  | 'statistics-serial'
  | 'statistics-characters';

/**
 * How much the archive has (#493). It is the last part of the page and comes after the documents of the views, so
 * nothing waits for it and nothing moves when it is there.
 */
export function Statistics({ isReady }: { isReady: boolean }) {
  const { text } = useLanguage();
  const { number } = useFormats();
  const myself = useMyself();
  const isInSight = useInSight();
  const seesDocuments = may(myself, 'view_document');
  const seesAll = may(myself, 'view_global_statistics');
  // For anybody else, each number is zero.
  const isUseful = seesDocuments || seesAll;
  const { data, error, refetch } = useQuery({
    ...statisticsQuery,
    enabled: isInSight && isReady && isUseful,
  });
  // While the page asks again, a query without data has no error. The button must not go away under the pointer.
  const [last, setLast] = useState(error);
  if (error && error !== last) setLast(error);
  const failure = error ?? (data ? null : last);
  if (!data && !failure) return null;
  const row = (name: NumberName, value: number, to?: string): ReactNode => (
    <div key={name}>
      <dt>{to ? <Link to={to}>{text(name)}</Link> : text(name)}</dt>
      <dd>{number(value)}</dd>
    </div>
  );
  const shares = data ? sharesOf(data.document_file_type_counts) : [];
  return (
    <section className={styles.add} aria-label={text('statistics')}>
      <h2>{text('statistics')}</h2>
      {failure && (
        <Failure error={failure} onRetry={() => void refetch()}>
          <p>{text('statistics-failed')}</p>
        </Failure>
      )}
      {data && (
        <dl className={styles.numbers}>
          {data.documents_inbox !== null &&
            row(
              'filter-inbox',
              data.documents_inbox,
              seesDocuments ? '/documents?is_in_inbox=true' : undefined,
            )}
          {row('title-documents', data.documents_total, seesDocuments ? '/documents' : undefined)}
          {data.current_asn > 0 && row('statistics-serial', data.current_asn)}
          {/* After an update, the server counts the old texts first. */}
          {data.character_count_is_complete && row('statistics-characters', data.character_count)}
          {kinds
            .filter(({ right }) => may(myself, right))
            .map(({ name, field, path }) => row(name, data[field], `/attributes/${path}`))}
        </dl>
      )}
      {shares.length > 0 && (
        <>
          <h3>{text('statistics-types')}</h3>
          <ul className={styles.shares}>
            {shares.map(({ type, count, part }) => {
              const name = type === undefined ? text('statistics-other') : typeName(type);
              const label = <bdi>{name}</bdi>;
              const isTiny = part < smallest;
              const percent = number(isTiny ? smallest : part, {
                style: 'percent',
                maximumFractionDigits: 1,
              });
              return (
                <li key={type ?? ''}>
                  {type !== undefined && seesDocuments ? (
                    <Link to={`/documents?${new URLSearchParams({ mime_type: type })}`}>{label}</Link>
                  ) : (
                    <span>{label}</span>
                  )}
                  <span className={styles.share}>{`${number(count)} · ${isTiny ? '< ' : ''}${percent}`}</span>
                  <span className={styles.track} aria-hidden="true">
                    <span style={{ inlineSize: `${part * 100}%` }} />
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      )}
      {data && seesAll && !myself.user.is_superuser && <p>{text('statistics-whole')}</p>}
    </section>
  );
}

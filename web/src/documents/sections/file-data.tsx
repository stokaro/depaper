import { useQuery } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { api, body, type Document } from '../../api/client.ts';
import type { components } from '../../api/schema.ts';
import { CopyButton } from '../../parts/copy-button.tsx';
import { Loading } from '../../parts/loading.tsx';
import { Failure } from '../../parts/message.tsx';
import { foreignLink } from '../../parts/safe-link.ts';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import { shownVersion } from '../shown-version.ts';
import { shorten } from './history-lines.ts';
import styles from './section.module.css';

type Metadata = components['schemas']['Metadata'];

/** An archive version has no other type. */
const pdf = 'application/pdf';

export interface FileDataSectionProps {
  document: Document;
}

/** Where the file comes from, and what is in it beside its text. */
export function FileDataSection({ document }: FileDataSectionProps) {
  const { text } = useLanguage();
  const formats = useFormats();
  const { id, modified } = document;
  const version = shownVersion(document);
  const { data, error, isFetching, refetch } = useQuery({
    queryKey: ['document-metadata', id, version, modified],
    queryFn: async ({ signal }) =>
      body(
        await api.GET('/api/documents/{id}/metadata/', {
          params: { path: { id }, query: { version } },
          signal,
        }),
      ),
    placeholderData: (data, old) => (old?.queryKey[2] === version ? data : undefined),
  });
  if (!data) {
    if (error && !isFetching) return <Failure error={error} onRetry={() => void refetch()} />;
    return <Loading />;
  }
  const size = (bytes: number | null) => (bytes === null ? text('file-missing') : formats.fileSize(bytes));
  return (
    <section className={styles.section} aria-label={text('section-metadata')}>
      {error && <Failure error={error} onRetry={() => void refetch()} />}
      <dl className={styles.values}>
        <Value name={text('column-modified')}>{formats.time(document.modified)}</Value>
        <Value name={text('column-added')}>{formats.time(document.added)}</Value>
      </dl>
      <FilePart title={text('file-original')}>
        <dl className={styles.values}>
          <Value name={text('file-original-name')}>{data.original_filename}</Value>
          <Value name={text('file-place')}>{data.media_filename}</Value>
          <Value name={text('file-type')}>{data.original_mime_type}</Value>
          <Value name={text('file-size-name')}>{size(data.original_size)}</Value>
          <Checksum name={text('file-checksum')} value={data.original_checksum} />
        </dl>
        <Properties of={data.original_metadata} title={text('file-original-properties')} />
      </FilePart>
      {data.has_archive_version && (
        <FilePart title={text('file-archive')}>
          <dl className={styles.values}>
            <Value name={text('file-place')}>{data.archive_media_filename}</Value>
            <Value name={text('file-type')}>{pdf}</Value>
            <Value name={text('file-size-name')}>{size(data.archive_size)}</Value>
            <Checksum name={text('file-checksum')} value={data.archive_checksum} />
          </dl>
          <Properties of={data.archive_metadata} title={text('file-archive-properties')} />
        </FilePart>
      )}
      {data.barcodes.length > 0 && <Barcodes barcodes={data.barcodes} />}
    </section>
  );
}

function FilePart({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.part} aria-label={title}>
      <h2>{title}</h2>
      {children}
    </section>
  );
}

/** A value that the server does not have, or does not show to this user, is left out. */
function Value({ name, children }: { name: string; children: ReactNode }) {
  if (children === null || children === undefined || children === '') return null;
  return (
    <div>
      <dt>{name}</dt>
      <dd>
        <bdi>{children}</bdi>
      </dd>
    </div>
  );
}

function Checksum({ name, value }: { name: string; value: string | null }) {
  if (!value) return null;
  return (
    <div>
      <dt translate="no">{name}</dt>
      <dd className={styles.copied}>
        <code translate="no">{value}</code>
        <CopyButton value={value} name={name} />
      </dd>
    </div>
  );
}

function Properties({ of, title }: { of: Metadata['original_metadata']; title: string }) {
  if (!of?.length) return null;
  return (
    <details className={styles.folded}>
      <summary>{title}</summary>
      <dl className={styles.values}>
        {of.map(({ namespace, prefix, key, value }) => (
          <div key={`${namespace} ${prefix} ${key} ${value}`}>
            <dt>
              <bdi>{prefix ? `${prefix}:${key}` : key}</bdi>
            </dt>
            <dd>
              <bdi>{value}</bdi>
            </dd>
          </div>
        ))}
      </dl>
    </details>
  );
}

function Barcodes({ barcodes }: { barcodes: Metadata['barcodes'] }) {
  const { text } = useLanguage();
  return (
    <>
      <h2 id="barcodes">{text('barcodes')}</h2>
      <table className={styles.table} aria-labelledby="barcodes">
        <thead>
          <tr>
            <th scope="col">{text('barcode-page')}</th>
            <th scope="col">{text('barcode-type')}</th>
            <th scope="col">{text('barcode-content')}</th>
          </tr>
        </thead>
        <tbody>
          {barcodes.map(({ page, format, value }) => (
            <tr key={`${page} ${format} ${value}`}>
              <td>{page}</td>
              <td translate="no">{format}</td>
              <td className={styles.copied}>
                <Content value={value} />
                <CopyButton value={value} name={shorten(value, 40)} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

/** Anybody can print a barcode. Only an address of the web is a link, and it is there as a whole. */
function Content({ value }: { value: string }) {
  const address = foreignLink(value);
  if (!address) return <bdi>{value}</bdi>;
  return (
    <a href={address.href} target="_blank" rel="noreferrer">
      <bdi>{value}</bdi>
    </a>
  );
}

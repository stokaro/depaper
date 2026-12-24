import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import type { CustomField, CustomValue, Document } from '../../api/client.ts';
import { titlesQuery } from '../../api/queries.ts';
import { CheckIcon, CrossIcon } from '../../parts/icons.tsx';
import { insideRow, RowLink } from '../../parts/row-link.tsx';
import { safeLink } from '../../parts/safe-link.ts';
import { UserText } from '../../parts/user-text.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import { customText } from '../custom-text.ts';
import { useList } from './context.tsx';
import styles from './parts.module.css';
import { Private, useDocumentLink } from './parts.tsx';

/** So many links to other documents have room in a list. */
const mostLinks = 2;

/** The titles of the linked documents. Nothing while they load. */
export type Titles = ReadonlyMap<number, string> | undefined;

/** One request for the whole page of the list, and none if no column needs a title. */
export function useLinkedTitles(
  documents: readonly Document[] | undefined,
  columns: readonly CustomField[],
): Titles {
  const ids = useMemo(() => {
    const fields = new Set(
      columns.flatMap(({ id, data_type }) => (data_type === 'documentlink' ? [id] : [])),
    );
    if (!fields.size) return [];
    const values = (documents ?? []).flatMap(({ custom_fields }) =>
      custom_fields.flatMap(({ field, value }) =>
        fields.has(field) && Array.isArray(value) ? value.slice(0, mostLinks) : [],
      ),
    );
    return [...new Set(values)];
  }, [documents, columns]);
  const { data, isPlaceholderData } = useQuery(titlesQuery(ids));
  return isPlaceholderData ? undefined : data;
}

function DocumentLink({ id, title }: { id: number; title: string }) {
  const { text } = useLanguage();
  const name = title || text('untitled', { id: String(id) });
  return (
    <RowLink {...useDocumentLink(id)} className={styles.link} dir="auto" title={name}>
      {name}
    </RowLink>
  );
}

function Links({ ids }: { ids: number[] }) {
  const { text } = useLanguage();
  const { titles } = useList();
  if (!titles) return null;
  const shown = ids.slice(0, mostLinks);
  const known = shown.filter((id) => titles.has(id));
  const hidden = shown.length - known.length;
  const more = ids.length - shown.length;
  return (
    <span className={styles.links}>
      {known.map((id) => (
        <DocumentLink key={id} id={id} title={titles.get(id) ?? ''} />
      ))}
      {hidden > 0 && <Private>{text('unavailable-documents', { count: hidden })}</Private>}
      {more > 0 && <span className={styles.more}>{text('more-tags', { more })}</span>}
    </span>
  );
}

/** What a document has in a custom field, or null without a value. */
function CustomInList({ field, value }: { field: CustomField; value: CustomValue | undefined }) {
  const { text } = useLanguage();
  const dates = useFormats();
  const words = customText(field, value, { text, dates });
  if (words === undefined) return null;
  if (typeof value === 'boolean') {
    return (
      <span className={styles.sign}>
        {value ? <CheckIcon /> : <CrossIcon />}
        <span className={styles.unseen}>{words}</span>
      </span>
    );
  }
  if (Array.isArray(value)) return <Links ids={value} />;
  const address = field.data_type === 'url' ? safeLink(words) : undefined;
  if (!address) return <UserText>{words}</UserText>;
  return (
    <a
      {...insideRow}
      className={styles.link}
      href={address}
      target="_blank"
      rel="noreferrer"
      dir="auto"
      title={words}
    >
      {words}
    </a>
  );
}

const customOf = ({ custom_fields }: Document, id: number) => custom_fields.find(({ field }) => field === id);

/** The cell of a table. Its column has the name. */
export const CustomCell = ({ document, field }: { document: Document; field: CustomField }) => (
  <CustomInList field={field} value={customOf(document, field.id)?.value} />
);

/** The custom fields on a card, each with its name. One without a value has only the name. */
export function CustomFacts({ document }: { document: Document }) {
  const { columns } = useList();
  return columns.map((field) => {
    const stored = customOf(document, field.id);
    return (
      stored && (
        <span key={field.id} className={styles.custom}>
          <UserText>{field.name}</UserText> <CustomInList field={field} value={stored.value} />
        </span>
      )
    );
  });
}

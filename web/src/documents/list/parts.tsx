import { type ReactNode, useState } from 'react';
import { Button, Dialog, DialogTrigger, Popover } from 'react-aria-components';
import type { Document, Tag } from '../../api/client.ts';
import { IconLink } from '../../parts/button.tsx';
import {
  CalendarIcon,
  DownloadIcon,
  FileIcon,
  FolderIcon,
  NoteIcon,
  OpenIcon,
  PeopleIcon,
  PersonIcon,
  PrivateIcon,
  SearchIcon,
} from '../../parts/icons.tsx';
import { insideRow, RowButton, RowLink } from '../../parts/row-link.tsx';
import { tagPath } from '../../parts/tag-tree.ts';
import { UserText } from '../../parts/user-text.tsx';
import { useMyself, usePreference } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import { downloadAddress, type FileOf, fileOf, thumbnailAddress } from '../../viewer/file.ts';
import { PreviewControl } from '../../viewer/preview-control.tsx';
import type { FieldId } from '../display.ts';
import { type OneOfField, readOneOf, readTags, tagState } from '../filters/choices.ts';
import { similarAddress } from '../list-address.ts';
import { TagLabel } from '../tag-label.tsx';
import { useList } from './context.tsx';
import styles from './parts.module.css';

/** The documents of the interface, with the way back to this list. */
export function useDocumentLink(id: number, section = 'details') {
  const { list } = useList();
  return { to: `/documents/${id}/${section}`, state: { list } };
}

export function useTitle(document: Pick<Document, 'id' | 'title'>): string {
  const { text } = useLanguage();
  return document.title || text('untitled', { id: String(document.id) });
}

export function TitleLink({ document }: { document: Document }) {
  const title = useTitle(document);
  return (
    <RowLink {...useDocumentLink(document.id)} className={styles.title} dir="auto" title={title}>
      {title}
    </RowLink>
  );
}

/** Stands in the place of something that the user may not see. */
export function Private({ count, children }: { count?: number; children?: string }) {
  const { text } = useLanguage();
  return (
    <span className={styles.private}>
      <PrivateIcon />
      {children ?? (count === undefined ? text('private') : text('private-tags', { count }))}
    </span>
  );
}

const kinds = {
  correspondent: PersonIcon,
  document_type: FileIcon,
  storage_path: FolderIcon,
  owner: PersonIcon,
} as const;

/** The name of one object of the document. A press filters the list by it. */
export function Attribute({
  field,
  id,
  hasIcon,
}: {
  field: OneOfField;
  id: number | null | undefined;
  hasIcon?: boolean;
}) {
  const { text } = useLanguage();
  const { names, filters, onFilter } = useList();
  const known = names[field];
  if (id == null || known === undefined) return null;
  const item = known?.get(id);
  if (!item) return <Private />;
  const { choice } = readOneOf(filters, field);
  const Icon = kinds[field];
  return (
    <RowButton
      className={styles.attribute}
      aria-pressed={!choice.isNegated && choice.ids.includes(id)}
      title={text('filter-by', { name: item.name })}
      onClick={() => onFilter(field, id)}
    >
      {hasIcon && <Icon />}
      <UserText>{item.name}</UserText>
    </RowButton>
  );
}

/** The first tags of a document, how many more there are, and how many the user may not see. */
export function Tags({ ids, limit }: { ids: number[]; limit: number }) {
  const { text, formats } = useLanguage();
  const { names, filters, onFilter } = useList();
  const showsPath = usePreference('tags.show_hierarchy');
  const all = names.tag;
  if (!all || !ids.length) return null;
  const nameOf = (tag: Tag) => (showsPath ? tagPath(tag, all) : [tag]).map(({ name }) => name).join(' › ');
  const known = ids
    .flatMap((id) => all.get(id) ?? [])
    .map((tag) => ({ tag, name: nameOf(tag) }))
    .sort((one, other) => one.name.localeCompare(other.name, formats));
  const { choice } = readTags(filters);
  const hidden = ids.length - known.length;
  const more = known.slice(limit);
  return (
    <span className={styles.tags}>
      {known.slice(0, limit).map(({ tag, name }) => (
        <RowButton
          key={tag.id}
          className={styles.tag}
          aria-pressed={tagState(choice, tag.id) === 'chosen'}
          title={text('filter-by', { name })}
          onClick={() => onFilter('tag', tag.id)}
        >
          <TagLabel tag={tag} name={name} />
        </RowButton>
      ))}
      {more.length > 0 && (
        <span className={styles.more} title={more.map(({ name }) => name).join(', ')}>
          {text('more-tags', { more: more.length })}
        </span>
      )}
      {hidden > 0 && <Private count={hidden} />}
    </span>
  );
}

/** The date of a document. A press shows all three dates. */
export function DateDetails({ document }: { document: Document }) {
  const { text } = useLanguage();
  const dates = useFormats();
  return (
    <DialogTrigger>
      <span {...insideRow}>
        <Button
          className={styles.date ?? ''}
          aria-label={text('dates-of', { date: dates.day(document.created), title: useTitle(document) })}
        >
          <CalendarIcon />
          {dates.day(document.created)}
        </Button>
      </span>
      <Popover className={styles.popover ?? ''}>
        <Dialog aria-label={text('dates')} className={styles.dates ?? ''}>
          <dl>
            <dt>{text('column-created')}</dt>
            <dd>{dates.day(document.created)}</dd>
            <dt>{text('column-added')}</dt>
            <dd>{dates.time(document.added)}</dd>
            <dt>{text('column-modified')}</dt>
            <dd>{dates.time(document.modified)}</dd>
          </dl>
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}

export const Serial = ({ number }: { number: number }) => <span className={styles.serial}>{number}</span>;

/** Everything about a document that is one short word or a number on a card. */
export function Facts({ document, children }: { document: Document; children?: ReactNode }) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const { visible } = useList();
  const dates = useFormats();
  const shows = (id: FieldId) => visible.includes(id);
  return (
    <div className={styles.facts}>
      {shows('created') && <DateDetails document={document} />}
      {shows('added') && (
        <span>
          {text('column-added')} {dates.dayOf(document.added)}
        </span>
      )}
      {shows('documenttype') && <Attribute field="document_type" id={document.document_type} hasIcon />}
      {shows('storagepath') && <Attribute field="storage_path" id={document.storage_path} hasIcon />}
      {shows('asn') && document.archive_serial_number !== null && (
        <span>
          <span className={styles.unseen}>{text('column-serial')} </span>
          <Serial number={document.archive_serial_number} />
        </span>
      )}
      {shows('pagecount') && document.page_count !== null && (
        <span>{text('pages', { count: document.page_count })}</span>
      )}
      {shows('note') && document.notes.length > 0 && <Notes document={document} />}
      {shows('owner') && document.owner !== user.id && (
        <Attribute field="owner" id={document.owner} hasIcon />
      )}
      {shows('shared') && document.is_shared_by_requester && <Shared />}
      {children}
    </div>
  );
}

export function Notes({ document }: { document: Document }) {
  const { text } = useLanguage();
  const count = document.notes.length;
  return (
    <span className={styles.sign} title={text('notes', { count })}>
      <NoteIcon />
      <span aria-hidden="true">{count}</span>
      <span className={styles.unseen}>{text('notes', { count })}</span>
    </span>
  );
}

export function Shared() {
  const { text } = useLanguage();
  return (
    <span className={styles.sign} title={text('shared')}>
      <PeopleIcon />
      <span className={styles.unseen}>{text('shared')}</span>
    </span>
  );
}

/** Looks at the file without opening the document, with the words of the search marked. */
export const Preview = ({ document }: { document: Document }) => (
  <PreviewControl document={document} words={useList().words} />
);

export function Download({ document }: { document: Document }) {
  const { text } = useLanguage();
  return (
    <IconLink
      label={text('download-document', { title: useTitle(document) })}
      icon={<DownloadIcon />}
      href={downloadAddress(document)}
      download
    />
  );
}

/** What can be done with a document without opening it. */
export function CardActions({ document }: { document: Document }) {
  const { text } = useLanguage();
  const title = useTitle(document);
  const { to, state } = useDocumentLink(document.id);
  const similar = text('find-similar-to', { title });
  return (
    <div className={styles.actions} {...insideRow}>
      <RowLink to={to} state={state} className={styles.open} aria-label={text('open-document', { title })}>
        <OpenIcon />
        {text('open')}
      </RowLink>
      <div className={styles.tools}>
        <Preview document={document} />
        <RowLink
          to={similarAddress(document.id)}
          className={styles.find}
          aria-label={similar}
          title={similar}
        >
          <SearchIcon />
        </RowLink>
        <Download document={document} />
      </div>
    </div>
  );
}

/** The first page as a small picture. The browser loads it when it comes near the window. */
export function Thumbnail({ document }: { document: FileOf }) {
  const isInverted = usePreference('dark_mode.thumb_inverted');
  const address = thumbnailAddress(fileOf(document));
  const [failed, setFailed] = useState<string>();
  if (failed === address) {
    return (
      <span className={styles.noPicture}>
        <FileIcon />
      </span>
    );
  }
  return (
    <img
      className={styles.picture}
      data-inverted={isInverted || undefined}
      src={address}
      alt=""
      loading="lazy"
      decoding="async"
      onError={() => setFailed(address)}
    />
  );
}

import type { UseQueryResult } from '@tanstack/react-query';
import { type ReactNode, useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Link, useNavigate } from 'react-router';
import type { CustomField } from '../api/client.ts';
import { customKey } from '../documents/custom-fields.ts';
import { DisplayContext, type Form, useFields } from '../documents/display.ts';
import {
  clickTag,
  type OneOfField,
  readTags,
  wordsToMark,
  writeOneOf,
  writeTags,
} from '../documents/filters/choices.ts';
import { ListContext } from '../documents/list/context.tsx';
import { useLinkedTitles } from '../documents/list/custom.tsx';
import { filtersFrom, searchText } from '../documents/list-address.ts';
import type { Names } from '../documents/names.ts';
import { useIsLong } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Failure } from '../parts/message.tsx';
import { UserText } from '../parts/user-text.tsx';
import { useLanguage } from '../text/language.tsx';
import { readRules } from '../views/rules.ts';
import { displayIn, listOf, savedAddress } from '../views/state.ts';
import { ViewPicture } from '../views/view-picture.tsx';
import { heightFor, type Place, type Readiness } from './places.ts';
import { PlainCards, PlainTable } from './plain-lists.tsx';
import type { Block, Documents } from './use-blocks.ts';
import styles from './view-block.module.css';

/** On a phone, a table has only so many columns. */
const onPhone = 2;

/** Pixels. Only a list without its documents is lower. */
const oneLine = 48;

/** Milliseconds. After this time, documents without the names of their tags are better than nothing. */
const longestForNames = 1000;

const noFilters = {};

interface BlockProps extends Block {
  answer: UseQueryResult<Documents>;
  names: Names;
  /** The names are there, or nobody can load them. */
  hasNames: boolean;
  /** All custom fields that the user may see, by their ID. */
  customFields: ReadonlyMap<number, CustomField> | null | undefined;
  /** How high the documents were the last time. */
  place: Place | undefined;
  onPlace: (place: Place) => void;
  /** The documents are here and have their height. From now on, `isShown` can be true. */
  onReady: (readiness: Readiness) => void;
  isShown: boolean;
  /** The block keeps its last height or the guess, and a longer list scrolls in it. */
  isHeld: boolean;
  /** The controls that move the block. */
  children?: ReactNode;
}

/** One saved view on the dashboard: its name, the number of its documents, and the first of them. */
export function ViewBlock(props: BlockProps) {
  const { address } = props;
  const display = useMemo(() => displayIn(address), [address]);
  return (
    <DisplayContext value={[display, () => {}]}>
      <BlockContent {...props} form={display.form} />
    </DisplayContext>
  );
}

function BlockContent({
  view,
  address,
  size,
  answer,
  names,
  hasNames,
  customFields,
  place,
  onPlace,
  onReady,
  isShown,
  isHeld,
  form,
  children,
}: BlockProps & { form: Form }) {
  const { text } = useLanguage();
  const navigate = useNavigate();
  const isPhone = useNarrow('phone');
  const { data, error, refetch } = answer;
  const documents = data?.results;

  const { visible, custom } = useFields();
  const shown = useMemo(() => {
    const own = [...(customFields?.values() ?? [])].filter((field) => custom.includes(customKey(field.id)));
    if (!isPhone || form !== 'table') return { visible, columns: own };
    // The first ones of the view, and not of the table.
    const known = [...visible, ...own.map((field) => customKey(field.id))] as string[];
    const first = (address.get('columns') ?? '').split(',').filter((name) => known.includes(name));
    const kept = first.slice(0, onPhone);
    return {
      visible: visible.filter((name) => kept.includes(name)),
      columns: own.filter((field) => kept.includes(customKey(field.id))),
    };
  }, [visible, custom, customFields, isPhone, form, address]);
  const titles = useLinkedTitles(documents, shown.columns);
  // The usual form and columns of a block are no change of the view.
  const list = useMemo(() => listOf(savedAddress(view), view), [view]);
  const context = useMemo(
    () => ({
      names,
      ...shown,
      titles,
      // The list behind the click has only this one filter, so nothing here is switched on.
      filters: noFilters,
      list,
      words: wordsToMark(filtersFrom(address)),
      onFilter: (kind: OneOfField | 'tag', one: number) => {
        const filters =
          kind === 'tag'
            ? writeTags(clickTag(readTags(noFilters).choice, one))
            : writeOneOf(kind, { ids: [one], isEmpty: false, isNegated: false });
        navigate(`/documents${searchText(new URLSearchParams(filters))}`);
      },
    }),
    [names, shown, titles, list, address, navigate],
  );
  const open = (document: number) => navigate(`/documents/${document}/details`, { state: { list } });

  const area = useRef<HTMLDivElement>(null);
  /** The documents have their own height here, also while the area around them keeps another one. */
  const inside = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState<number>();
  useLayoutEffect(() => setWidth(area.current?.clientWidth), []);
  const last = heightFor(place, form, width);
  const reserved = last === undefined ? undefined : `${last}px`;
  const hasData = !!data;
  /** A list of React Aria is empty at first. */
  const [hasHeight, setHasHeight] = useState(false);
  const note = useEffectEvent(() => {
    const height = inside.current?.offsetHeight ?? 0;
    if (!area.current || (documents?.length && height < oneLine)) return;
    setHasHeight(true);
    if (hasNames) onPlace({ form, width: area.current.clientWidth, height });
  });
  useEffect(() => {
    if (!hasData || !inside.current) return;
    // The lists of React Aria are complete only some moments later, and the window can change.
    const watch = new ResizeObserver(note);
    watch.observe(inside.current);
    return () => watch.disconnect();
  }, [hasData]);
  const tellReady = useEffectEvent((readiness: Readiness) => {
    // The names do not always change the height, and then nothing else notes it.
    note();
    onReady(readiness);
  });
  useEffect(() => {
    if (!hasData || !hasHeight) return;
    if (!hasNames) {
      const timer = setTimeout(() => tellReady('early'), longestForNames);
      return () => clearTimeout(timer);
    }
    // The list draws the names first, and only then it has its height.
    const frame = requestAnimationFrame(() => tellReady('complete'));
    return () => cancelAnimationFrame(frame);
  }, [hasData, hasHeight, hasNames]);
  /** The documents are here, and nobody sees them yet. */
  const isHidden = hasData && !isShown;
  const isWaiting = !error && (!hasData || isHidden);
  const isLong = useIsLong(isWaiting);
  const hasUnusable = useMemo(() => readRules(view.filter_rules).unusable.length > 0, [view]);

  const content = () => {
    if (documents?.length) {
      const props = { documents, label: view.name, onOpen: open };
      return (
        <ListContext value={context}>
          {form === 'table' ? (
            <PlainTable {...props} isTight={isPhone} />
          ) : (
            <PlainCards {...props} isLarge={form === 'largeCards'} />
          )}
        </ListContext>
      );
    }
    if (documents) return <p className={styles.empty}>{text('dashboard-view-empty')}</p>;
    if (error)
      return (
        <Failure error={error} onRetry={() => void refetch()}>
          <p>{text('dashboard-view-failed')}</p>
        </Failure>
      );
    return undefined;
  };
  return (
    <>
      <header className={styles.heading}>
        <ViewPicture name={view.icon} />
        <h2>
          <Link to={`/view/${view.id}`}>
            <UserText>{view.name}</UserText>
          </Link>
        </h2>
        {data && <span className={styles.count}>{text('document-count', { count: data.count })}</span>}
        <span className={styles.controls}>{children}</span>
      </header>
      {hasUnusable && <p className={styles.note}>{text('dashboard-view-unusable')}</p>}
      {data && error && (
        <Failure error={error} onRetry={() => void refetch()}>
          <p>{text('dashboard-view-failed')}</p>
        </Failure>
      )}
      <div
        ref={area}
        className={styles.area}
        aria-busy={isWaiting}
        data-form={form}
        // A message can need more than the place, so only documents are held in it.
        data-waits={!hasData || isHidden || undefined}
        data-held={(isShown && isHeld && hasData) || undefined}
        style={
          { '--rows': Math.min(size, 10), ...(reserved && { '--place': reserved }) } as React.CSSProperties
        }
      >
        {/* For the moment in which only the height is missing, a text would flash. */}
        {isWaiting && !(isHidden && hasNames) && (
          <p className={styles.waiting}>
            {text('loading')}
            {isLong && ` – ${text('loading-long')}`}
          </p>
        )}
        <div ref={inside} data-hidden={isHidden || undefined}>
          {content()}
        </div>
      </div>
    </>
  );
}

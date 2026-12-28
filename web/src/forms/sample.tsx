import type { UseQueryResult } from '@tanstack/react-query';
import { type ReactNode, useEffect, useState } from 'react';
import type { Document } from '../api/client.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { ChoiceField, type Typed } from '../parts/choice-fields.tsx';
import { BackIcon, ForwardIcon, MinusIcon, PlusIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { useTitleSearch } from '../parts/title-search.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import type { Size } from './area.ts';
import styles from './forms.module.css';
import { picture } from './requests.ts';

interface Picture {
  url?: string;
  size?: Size;
  error?: Error;
}

/** A file belongs to this editor and this document version only. */
export function usePicture(id: number | null, page: number, version: number | null) {
  const [attempt, retry] = useState(0);
  const key = [id, page, version, attempt].join('/');
  const [loaded, setLoaded] = useState<Picture & { key: string }>();
  useEffect(() => {
    if (id === null || version === null) return;
    const controller = new AbortController();
    const { signal } = controller;
    let url: string | undefined;
    async function load(doc: number, file: number) {
      const blob = await picture(doc, page, file, signal);
      if (signal.aborted) return;
      const image = new Image();
      url = URL.createObjectURL(blob);
      image.src = url;
      await image.decode();
      if (!signal.aborted)
        setLoaded({ url, key, size: { width: image.naturalWidth, height: image.naturalHeight } });
    }
    load(id, version).catch((error) => {
      if (!signal.aborted) setLoaded({ key, error });
    });
    return () => {
      controller.abort();
      if (url) URL.revokeObjectURL(url);
    };
  }, [key, id, page, version]);
  const current: Picture = loaded?.key === key ? loaded : {};
  return { ...current, retry: () => retry(attempt + 1) };
}

export function Sample({
  id,
  onChoose,
  typed,
  type,
  show,
  page,
  pages,
  details,
  image,
  children,
}: {
  id: number | null;
  onChoose: (next: number | null) => void;
  typed: Typed | undefined;
  type: (input: Typed | undefined) => void;
  show: (next: number) => void;
  page: number;
  pages: number;
  details: UseQueryResult<Document>;
  image: ReturnType<typeof usePicture>;
  children: (pan: boolean) => ReactNode;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { items, found, ...search } = useTitleSearch(typed, { withDate: true });
  const [pan, setPan] = useState(false);
  const [zoom, setZoom] = useState(100);
  const doc = details.error ? undefined : details.data;
  const chosen = doc
    ? { id: doc.id, name: (doc.title || text('untitled', { id: String(doc.id) })) + ' · ' + doc.created }
    : undefined;
  const loaded = id === null || !!image.url;
  return (
    <section className={styles.sample} aria-label={text('forms-sample')}>
      {may(myself, 'view_document') && (
        <ChoiceField
          label={text('forms-sample')}
          value={id}
          items={typed || !chosen ? items : [chosen]}
          typed={typed}
          onTyped={type}
          onChange={(choice) => {
            onChoose(choice);
            setZoom(100);
          }}
          search={{ ...search, chosen }}
        />
      )}
      {id === null && <p>{text('forms-choose')}</p>}
      {id !== null &&
        (details.error ? (
          <Message kind="alarm">{text('forms-unavailable')}</Message>
        ) : image.error ? (
          <Failure error={image.error} onRetry={image.retry} />
        ) : !image.url ? (
          <Loading />
        ) : null)}
      <div className={styles.row}>
        <ActionButton
          isDisabled={page <= 1}
          onPress={() => show(page - 1)}
          aria-label={text('previous-page')}
        >
          <BackIcon />
        </ActionButton>
        <span role="status">
          {text('page-number', { page })} {text('page-of', { count: pages })}
        </span>
        <ActionButton
          isDisabled={page >= pages}
          onPress={() => show(page + 1)}
          aria-label={text('next-page')}
        >
          <ForwardIcon />
        </ActionButton>
        <ActionButton
          isDisabled={zoom <= 50}
          onPress={() => setZoom(zoom - 25)}
          aria-label={text('zoom-out')}
        >
          <MinusIcon />
        </ActionButton>
        <ActionButton
          onPress={() => setZoom(100)}
          aria-label={text('forms-zoom', { zoom })}
        >{`${zoom}%`}</ActionButton>
        <ActionButton
          isDisabled={zoom >= 400}
          onPress={() => setZoom(zoom + 25)}
          aria-label={text('zoom-in')}
        >
          <PlusIcon />
        </ActionButton>
        <ActionButton aria-pressed={pan} onPress={() => setPan(!pan)}>
          {text('forms-pan')}
        </ActionButton>
      </div>
      {loaded && (
        <>
          <p>{text(pan ? 'forms-pan-help' : 'forms-draw')}</p>
          {/* biome-ignore lint/a11y/noNoninteractiveTabindex: the zoomed page scrolls in two directions with the keyboard */}
          <section className={styles.viewport} aria-label={text('forms-preview')} tabIndex={0}>
            <div style={{ width: zoom + '%' }}>{children(pan)}</div>
          </section>
        </>
      )}
    </section>
  );
}

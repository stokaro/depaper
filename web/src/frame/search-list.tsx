import { useQuery, useQueryClient } from '@tanstack/react-query';
import { type MouseEvent, type RefObject, useEffect, useEffectEvent, useState } from 'react';
import { Link, useHref, useLocation, useNavigate } from 'react-router';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import { DownloadIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import frame from './global-search.module.css';
import { editKey, modified } from './global-search.tsx';
import styles from './search-list.module.css';
import { type EditTarget, isEditKind, mayEdit, type ResultAction, resultGroups } from './search-results.ts';

const loadEditor = async () => (await import('./search-editor.tsx')).SearchEditor;

export interface SearchListProps {
  id: string;
  typed: string;
  /** The field has the focus, and its text is long enough. */
  isOpen: boolean;
  /** The text of the last question. It stays while the list is closed. */
  settled: string;
  onSettled: (text: string) => void;
  section: RefObject<HTMLElement | null>;
  field: RefObject<HTMLInputElement | null>;
  /** The user goes somewhere else. */
  onDismiss: () => void;
  /** An open editor has the focus, and the list stays below it. */
  onEditing: (isEditing: boolean) => void;
}

/** The results below the field, with their keys and their editor. The browser loads this when the field has the focus. */
export function SearchList({
  id: listId,
  typed,
  isOpen,
  settled,
  onSettled,
  section,
  field,
  onDismiss: dismiss,
  onEditing,
}: SearchListProps) {
  const { text } = useLanguage();
  const formats = useFormats();
  const myself = useMyself();
  const dbOnly = usePreference('search.db_only');
  const [edit, setEdit] = useState<EditTarget>();
  const [linkDismissed, setLinkDismissed] = useState(false);
  const navigate = useNavigate();
  const location = useLocation();
  const here = useHref(location.pathname);
  const client = useQueryClient();
  const isShown = isOpen && typed === settled;
  const addressOfEdit = (target: EditTarget) => {
    const search = new URLSearchParams(location.search);
    search.set(editKey, `${target.kind}:${target.id}`);
    return `${here}?${search}`;
  };

  const linked = new URLSearchParams(location.search).get(editKey);
  const [kind, id] = linked?.split(':') ?? [];
  const linkedEdit =
    !linkDismissed &&
    kind &&
    isEditKind(kind) &&
    Number.isSafeInteger(Number(id)) &&
    Number(id) > 0 &&
    mayEdit(myself, kind)
      ? { kind, id: Number(id) }
      : undefined;
  const editing = edit ?? linkedEdit;
  const openEditor = (event: MouseEvent<HTMLAnchorElement>, target: EditTarget) => {
    if (modified(event) || event.shiftKey || event.altKey) return;
    event.preventDefault();
    event.currentTarget.focus();
    setEdit(target);
    onEditing(true);
  };

  useEffect(() => {
    if (!isOpen) return;
    const timer = setTimeout(() => onSettled(typed), 500);
    return () => clearTimeout(timer);
  }, [isOpen, typed, onSettled]);
  const found = useQuery({
    queryKey: ['global-search', settled, dbOnly],
    enabled: isShown,
    gcTime: 0,
    retry: false,
    queryFn: async ({ signal }) =>
      body(
        await api.GET('/api/search/', {
          params: { query: { query: settled, ...(dbOnly && { db_only: true }) } },
          signal: AbortSignal.any([signal, answerLimit()]),
        }),
      ),
  });
  const groups = isShown && found.data ? resultGroups(found.data, myself) : [];
  const press = useEffectEvent((event: KeyboardEvent) => {
    if (event.isComposing || !(event.target instanceof HTMLElement)) return;
    const { target, key } = event;
    const atField = target === field.current;
    const row = target.closest('li');
    const results = Array.from(section.current?.querySelectorAll<HTMLAnchorElement>('a[data-result]') ?? []);
    // Without a single result, Enter in the field opens the list of the documents.
    const [only] = results;
    if (key === 'Enter' && atField && only && isShown && found.data?.total === 1) {
      event.preventDefault();
      if (modified(event)) window.open(only.href, '_blank', 'noopener');
      else only.click();
    }
    if (key === 'Enter' && modified(event) && target instanceof HTMLAnchorElement) {
      event.preventDefault();
      window.open(target.href, '_blank', 'noopener');
    }
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      const actions = results.filter((result) => result.dataset.secondary === undefined);
      if (!actions.length) return;
      event.preventDefault();
      const active = actions.findIndex((link) => link.closest('li') === row && !atField);
      const next = key === 'ArrowDown' ? active + 1 : active < 0 ? actions.length - 1 : active - 1;
      (actions[next] ?? field.current)?.focus();
    }
    if (row && (key === 'ArrowLeft' || key === 'ArrowRight')) {
      const links = Array.from(row.querySelectorAll<HTMLAnchorElement>('a[data-result]'));
      const last = links[1];
      if (!last) return;
      event.preventDefault();
      const rtl = getComputedStyle(row).direction === 'rtl';
      (key === (rtl ? 'ArrowLeft' : 'ArrowRight') ? last : links[0])?.focus();
    }
  });
  // The keys of the field come here first, and the field takes what is left.
  useEffect(() => {
    const { current: area } = section;
    const listen = (event: KeyboardEvent) => press(event);
    area?.addEventListener('keydown', listen);
    return () => area?.removeEventListener('keydown', listen);
  }, [section]);
  const actionLink = (action: ResultAction, name: string, secondary: boolean, date?: string) => {
    const contents = secondary ? (
      'download' in action ? (
        <DownloadIcon />
      ) : (
        text('edit')
      )
    ) : (
      <>
        <span dir="auto">{name}</span>
        {date && <time dateTime={date}>{formats.day(date)}</time>}
      </>
    );
    const shared = {
      'data-result': '',
      ...(secondary && { 'data-secondary': '' }),
      // WebKit can blur the field and remove the result between the press and the click.
      onMouseDown: (event: MouseEvent<HTMLAnchorElement>) => {
        if (event.button === 0) event.preventDefault();
      },
    };
    if ('to' in action)
      return (
        <Link {...shared} to={action.to} onClick={(event) => !modified(event) && dismiss()}>
          {contents}
        </Link>
      );
    if ('download' in action)
      return (
        <a {...shared} href={action.download} aria-label={text('global-search-download', { name })}>
          {contents}
        </a>
      );
    const title = text('global-search-edit', { name });
    if (action.isDisabled)
      return (
        <button type="button" disabled aria-label={title} className={styles.disabled}>
          {contents}
        </button>
      );
    return (
      <a
        {...shared}
        href={addressOfEdit(action.edit)}
        aria-label={title}
        onClick={(event) => openEditor(event, action.edit)}
      >
        {contents}
      </a>
    );
  };
  const closeEditor = () => {
    if (edit) onEditing(false);
    setEdit(undefined);
    if (linkedEdit) {
      setLinkDismissed(true);
      const search = new URLSearchParams(location.search);
      search.delete(editKey);
      void navigate(
        { search: search.toString(), hash: location.hash },
        { replace: true, preventScrollReset: true },
      );
    }
    void client.invalidateQueries({ queryKey: ['global-search'] });
    if (!edit) requestAnimationFrame(() => field.current?.focus());
  };

  return (
    <>
      {isOpen && (
        <div id={listId} className={`${frame.results} ${styles.results}`}>
          <span role="status" className={groups.length ? frame.unseen : frame.status}>
            {groups.length
              ? text('global-search-count', { count: found.data?.total ?? 0 })
              : !isShown || found.isPending
                ? text('global-search-wait')
                : found.isError
                  ? text('global-search-failed')
                  : text('global-search-empty')}
          </span>
          {groups.map(({ title, items }) => (
            <section key={title} aria-label={text(title)}>
              <h2>{text(title)}</h2>
              <ul>
                {items.map(({ id, name, actions, date }) => {
                  const [main, side] = actions;
                  const title = name || text('untitled', { id: String(id) });
                  return (
                    <li key={id}>
                      {main && actionLink(main, title, false, date)}
                      {side && actionLink(side, title, true)}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
      )}
      {editing && <LaterDialog load={loadEditor} target={editing} isOpen onClose={closeEditor} />}
    </>
  );
}

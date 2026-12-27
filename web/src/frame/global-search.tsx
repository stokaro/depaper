import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  type MouseEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type Ref,
  useEffect,
  useId,
  useImperativeHandle,
  useRef,
  useState,
} from 'react';
import { flushSync } from 'react-dom';
import { Link, useHref, useLocation, useNavigate } from 'react-router';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import { may } from '../pages/table.ts';
import { focusContent } from '../parts/focus.ts';
import { DownloadIcon, SearchIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { useNarrow } from '../parts/media.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './global-search.module.css';
import { type EditTarget, isEditKind, mayEdit, type ResultAction, resultGroups } from './search-results.ts';

const loadEditor = async () => (await import('./search-editor.tsx')).SearchEditor;
const editKey = 'edit-search-result';
const modified = (event: { ctrlKey: boolean; metaKey: boolean }) => event.ctrlKey || event.metaKey;

/** A short, cancelable search. Results belong to the exact input even during the pause. */
export function GlobalSearch({ focusSearch }: { focusSearch: Ref<() => void> }) {
  const { text } = useLanguage();
  const formats = useFormats();
  const myself = useMyself();
  const dbOnly = usePreference('search.db_only');
  const more = usePreference('search.more_link');
  const input = useRef<HTMLInputElement>(null);
  const section = useRef<HTMLElement>(null);
  const listId = useId();
  const [value, setValue] = useState('');
  const [settled, setSettled] = useState('');
  const [focused, setFocused] = useState(false);
  const [isScrollingDown, setScrollingDown] = useState(false);
  const [edit, setEdit] = useState<EditTarget>();
  const [linkDismissed, setLinkDismissed] = useState(false);
  const phone = useNarrow('phone');
  const navigate = useNavigate();
  const location = useLocation();
  const here = useHref(location.pathname);
  const client = useQueryClient();
  const typed = value.trim();
  const isReady = [...typed].length >= 3;
  const isOpen = (focused || edit !== undefined) && isReady;
  const isShown = isOpen && typed === settled;
  const canList = may(myself, 'view_document');
  const list = `/documents?${new URLSearchParams({ [more === 'advanced' ? 'query' : 'text']: typed })}`;
  const routeList = useHref(list);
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
  };

  useEffect(() => {
    if (!isOpen) return;
    const timer = setTimeout(() => setSettled(typed), 500);
    return () => clearTimeout(timer);
  }, [isOpen, typed]);
  useEffect(() => {
    if (!phone) return;
    const main = document.getElementById('content');
    if (!main) return;
    let last = main.scrollTop;
    let lastGesture = -Infinity;
    const gesture = () => {
      lastGesture = performance.now();
    };
    const key = (event: KeyboardEvent) => {
      if (event.target !== main) return;
      switch (event.key) {
        case 'ArrowDown':
        case 'ArrowUp':
        case 'PageDown':
        case 'PageUp':
        case 'Home':
        case 'End':
        case ' ':
          gesture();
      }
    };
    const check = () => {
      const now = main.scrollTop;
      // A field or popover can scroll itself into view. Keep the header stable
      // while the browser is finding the position of that control.
      if (now === 0) setScrollingDown(false);
      else if (now !== last && performance.now() - lastGesture < 500) setScrollingDown(now > last);
      last = now;
    };
    const connection = new AbortController();
    const options = { passive: true, signal: connection.signal };
    main.addEventListener('wheel', gesture, options);
    main.addEventListener('touchmove', gesture, options);
    main.addEventListener('keydown', key, options);
    main.addEventListener('scroll', check, options);
    return () => connection.abort();
  }, [phone]);
  useImperativeHandle(
    focusSearch,
    () => () => {
      flushSync(() => setScrollingDown(false));
      input.current?.focus({ preventScroll: true });
    },
    [],
  );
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
  const dismiss = () => {
    setValue('');
    setSettled('');
    setFocused(false);
  };
  const showList = (newTab: boolean) => {
    if (!canList || !typed) return;
    if (newTab) window.open(routeList, '_blank', 'noopener');
    else {
      dismiss();
      navigate(list, { state: { byKey: true } });
      focusContent();
    }
  };
  const available = () =>
    Array.from(section.current?.querySelectorAll<HTMLAnchorElement>('a[data-result]') ?? []);
  const keyboard = (event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.nativeEvent.isComposing) return;
    const field = input.current;
    const atField = event.target === field;
    const results = available();
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if (value) {
        setValue('');
        setSettled('');
        field?.focus();
      } else focusContent();
    }
    if (event.key === 'Enter' && atField) {
      event.preventDefault();
      const result = found.data?.total === 1 && isShown && results[0];
      if (result) {
        if (modified(event)) window.open(result.href, '_blank', 'noopener');
        else result.click();
      } else showList(modified(event));
    }
    if (event.key === 'Enter' && !atField && modified(event) && event.target instanceof HTMLAnchorElement) {
      event.preventDefault();
      window.open(event.target.href, '_blank', 'noopener');
    }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const actions = results.filter((result) => result.dataset.secondary === undefined);
      if (!actions.length) return;
      event.preventDefault();
      const row = (event.target as HTMLElement).closest('li');
      const active = actions.findIndex((link) => link.closest('li') === row && !atField);
      const next = event.key === 'ArrowDown' ? active + 1 : active < 0 ? actions.length - 1 : active - 1;
      (actions[next] ?? field)?.focus();
    }
    if (!atField && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      const row = (event.target as HTMLElement).closest('li');
      const links = Array.from(row?.querySelectorAll<HTMLAnchorElement>('a[data-result]') ?? []);
      const last = links[1];
      if (!last) return;
      event.preventDefault();
      const rtl = getComputedStyle(row as Element).direction === 'rtl';
      (event.key === (rtl ? 'ArrowLeft' : 'ArrowRight') ? last : links[0])?.focus();
    }
  };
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
    const shared = { 'data-result': '', ...(secondary && { 'data-secondary': '' }) };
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
    // Keep the result in the page while the dialog restores focus to its link.
    if (edit) setFocused(true);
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
    if (!edit) requestAnimationFrame(() => input.current?.focus());
  };

  return (
    <>
      {/* Key handling belongs to the field and the result links inside this landmark. */}
      <search
        ref={section}
        className={styles.search}
        hidden={phone && isScrollingDown && !focused}
        aria-label={text('global-search')}
        onFocus={() => setFocused(true)}
        onBlur={(event) => !event.currentTarget.contains(event.relatedTarget) && setFocused(false)}
        onKeyDown={keyboard}
        data-takes-escape={focused ? '' : undefined}
      >
        <div className={styles.field}>
          <input
            ref={input}
            type="search"
            value={value}
            maxLength={4096}
            aria-label={text('global-search')}
            aria-controls={isOpen ? listId : undefined}
            placeholder={text('global-search')}
            onChange={(event) => setValue(event.target.value)}
          />
          {canList && (
            <button
              type="button"
              aria-label={text('global-search-list')}
              disabled={!typed}
              onClick={() => showList(false)}
            >
              <SearchIcon />
            </button>
          )}
        </div>
        {isOpen && (
          <div id={listId} className={styles.results}>
            <span role="status" className={groups.length ? styles.unseen : styles.status}>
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
      </search>
      {editing && <LaterDialog load={loadEditor} target={editing} isOpen onClose={closeEditor} />}
    </>
  );
}

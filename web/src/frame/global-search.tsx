import {
  type KeyboardEvent as ReactKeyboardEvent,
  type Ref,
  type SyntheticEvent,
  useEffect,
  useId,
  useImperativeHandle,
  useRef,
  useState,
} from 'react';
import { flushSync } from 'react-dom';
import { useHref, useLocation, useNavigate } from 'react-router';
import { may } from '../pages/table.ts';
import { focusContent } from '../parts/focus.ts';
import { LaterPart } from '../parts/later-part.tsx';
import { useNarrow } from '../parts/media.ts';
import { SearchIcon } from '../parts/start-icons.tsx';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './global-search.module.css';
import type { SearchListProps } from './search-list.tsx';

const loadList = async () => (await import('./search-list.tsx')).SearchList;
/** A link to a result that opens its editor. */
export const editKey = 'edit-search-result';
export const modified = (event: { ctrlKey: boolean; metaKey: boolean }) => event.ctrlKey || event.metaKey;

/** For React, the editor of a result is inside of the search too, although it stands above the page. */
const isInside = ({ currentTarget, target }: SyntheticEvent) =>
  target instanceof Node && currentTarget.contains(target);

/**
 * A short, cancelable search. Results belong to the exact input even during the pause. Everything that needs a
 * result is in search-list.tsx, because most people open the interface without a search.
 */
export function GlobalSearch({ focusSearch }: { focusSearch: Ref<() => void> }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const more = usePreference('search.more_link');
  const input = useRef<HTMLInputElement>(null);
  const section = useRef<HTMLElement>(null);
  const listId = useId();
  const [value, setValue] = useState('');
  const [settled, setSettled] = useState('');
  const [focused, setFocused] = useState(false);
  const [isScrollingDown, setScrollingDown] = useState(false);
  const [isEditing, setEditing] = useState(false);
  const phone = useNarrow('phone');
  const navigate = useNavigate();
  const { search } = useLocation();
  const typed = value.trim();
  const isOpen = (focused || isEditing) && [...typed].length >= 3;
  const canList = may(myself, 'view_document');
  const list = `/documents?${new URLSearchParams({ [more === 'advanced' ? 'query' : 'text']: typed })}`;
  const routeList = useHref(list);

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
  const keyboard = (event: ReactKeyboardEvent<HTMLElement>) => {
    if (event.nativeEvent.isComposing || !isInside(event)) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if (value) {
        setValue('');
        setSettled('');
        input.current?.focus();
      } else focusContent();
    }
    if (event.key !== 'Enter' || event.target !== input.current || event.isDefaultPrevented()) return;
    event.preventDefault();
    showList(modified(event));
  };

  return (
    // Key handling belongs to the field and the result links inside this landmark.
    <search
      ref={section}
      className={styles.search}
      hidden={phone && isScrollingDown && !focused}
      aria-label={text('global-search')}
      onFocus={(event) => {
        if (!isInside(event)) return;
        setFocused(true);
        // So it is there when somebody has typed enough. If this fails, the list says so.
        loadList().catch(() => {});
      }}
      onBlur={(event) => {
        if (isInside(event) && !event.currentTarget.contains(event.relatedTarget)) setFocused(false);
      }}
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
      {(isOpen || isEditing || new URLSearchParams(search).has(editKey)) && (
        <LaterPart<SearchListProps>
          load={loadList}
          waiting={
            isOpen && (
              <div className={styles.results}>
                <span role="status" className={styles.status}>
                  {text('global-search-wait')}
                </span>
              </div>
            )
          }
          failedClass={isOpen ? styles.results : styles.unseen}
          id={listId}
          typed={typed}
          isOpen={isOpen}
          settled={settled}
          onSettled={setSettled}
          section={section}
          field={input}
          onDismiss={dismiss}
          onEditing={(isEditing) => {
            setEditing(isEditing);
            // The result stays in the page while the dialog gives the focus back to its link.
            if (!isEditing) setFocused(true);
          }}
        />
      )}
    </search>
  );
}

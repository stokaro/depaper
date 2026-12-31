import { type CSSProperties, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Dialog, Modal, ModalOverlay } from 'react-aria-components';
import { useLocation, useNavigate } from 'react-router';
import type { Myself } from '../api/client.ts';
import { useListAddress } from '../documents/stored-display.ts';
import { may, isOpen as mayVisit, pages } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { focusContent } from '../parts/focus.ts';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './tour.module.css';

function stepsFor(myself: Myself) {
  const steps = [
    {
      page: 'dashboard',
      title: 'title-dashboard',
      detail: 'tour-dashboard',
      target: '[data-tour="dashboard"]',
    },
    { page: 'dashboard', title: 'upload', detail: 'tour-upload', target: '[data-tour="upload"]' },
    {
      page: 'documents',
      title: 'title-documents',
      detail: 'tour-documents',
      target: '[data-tour="documents"]',
    },
    { page: 'documents', title: 'filters', detail: 'tour-filters', target: '[data-tour="filters"]' },
    { page: 'savedviews', title: 'title-saved-views', detail: 'tour-saved', target: '#content header' },
    { page: 'attributes', title: 'title-attributes', detail: 'tour-attributes', target: '#content nav' },
    { page: 'mail', title: 'title-mail', detail: 'tour-mail', target: '#content section>header' },
    { page: 'workflows', title: 'title-workflows', detail: 'tour-workflows', target: '#content header' },
    { page: 'tasks', title: 'title-tasks', detail: 'tour-tasks', target: '#content nav' },
    { page: 'settings', title: 'title-settings', detail: 'tour-settings', target: '#content nav' },
  ] as const;
  return steps.flatMap((step) => {
    if (step.title === 'upload' && !may(myself, 'add_document')) return [];
    const page = pages.find(({ path }) => path === step.page);
    if (!page || !mayVisit(page, myself)) return [];
    const part = page.parts?.find((item) => mayVisit(item, myself));
    const path = part ? `/${page.path}/${part.path}` : `/${page.path}`;
    return [{ ...step, path }];
  });
}

interface Place {
  marker: CSSProperties;
  card: CSSProperties;
}

/** Make space for the text on the side with more room, even on a phone in landscape. */
function placeOf(element: Element): Place {
  const box = element.getBoundingClientRect();
  const width = document.documentElement.clientWidth;
  const height = document.documentElement.clientHeight;
  const left = Math.max(0, box.left - 4);
  const right = Math.min(width, box.right + 4);
  const top = Math.max(0, box.top - 4);
  const bottom = Math.min(height, box.bottom + 4);
  const below = height - bottom;
  return {
    marker: { left, top, width: right - left, height: bottom - top },
    card: {
      left: `clamp(min(13rem, 50%), ${(right + left) / 2}px, max(50%, 100% - 13rem))`,
      ...(below >= top ? { top: bottom + 12 } : { bottom: height - top + 12 }),
      maxHeight: Math.max(below, top) - 24,
    },
  };
}

/** A page can load in parts, and restoring a saved scroll position can move a control after it appears. */
function usePlace(selector: string | undefined) {
  const [place, setPlace] = useState<Place>();
  useLayoutEffect(() => {
    setPlace(undefined);
    const area = document.getElementById('content');
    if (!selector || !area) return;
    let target: Element | null = null;
    const position = () => {
      if (target) setPlace(placeOf(target));
    };
    const size = new ResizeObserver(position);
    const find = () => {
      const current = document.querySelector(selector);
      if (target !== current) {
        size.disconnect();
        target = current;
        if (target) {
          size.observe(target);
          target.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        } else setPlace(undefined);
      }
      position();
    };
    const changes = new MutationObserver(find);
    changes.observe(area, { childList: true, subtree: true });
    window.addEventListener('resize', position);
    window.addEventListener('scroll', position, true);
    find();
    return () => {
      size.disconnect();
      changes.disconnect();
      window.removeEventListener('resize', position);
      window.removeEventListener('scroll', position, true);
    };
  }, [selector]);
  return place;
}

export function Tour({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
  const steps = stepsFor(useMyself());
  const [index, setIndex] = useState(0);
  const [first] = steps;
  // The dashboard is open to everyone. Permissions can change during the tour.
  const current = steps[index] ?? first;
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const here = !!current && (pathname === current.path || pathname.startsWith(`${current.path}/`));
  const shown = here ? current?.detail : undefined;
  const place = usePlace(here ? current?.target : undefined);
  const words = useRef<HTMLDivElement>(null);
  const list = useListAddress();
  const path = current?.page === 'documents' ? list : current?.path;
  useEffect(() => {
    if (path) void navigate(path, { replace: true, state: { byKey: true } });
  }, [path, navigate]);
  useLayoutEffect(() => {
    if (shown) words.current?.focus();
  }, [shown]);
  const finish = () => {
    save({ tour_complete: true });
    onClose();
    requestAnimationFrame(focusContent);
  };
  const last = index >= steps.length - 1;
  const forward = () => (last ? finish() : setIndex(index + 1));
  const back = () => setIndex(Math.max(0, index - 1));
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      if (!words.current?.closest('[role=dialog]')?.contains(document.activeElement)) return;
      if (event.key === 'ArrowLeft') back();
      else if (
        event.key === 'ArrowRight' ||
        (event.key === 'Enter' && document.activeElement === words.current)
      )
        forward();
      else return;
      event.preventDefault();
      event.stopPropagation();
    };
    document.addEventListener('keydown', key, true);
    return () => document.removeEventListener('keydown', key, true);
  });
  if (!current) return null;
  return (
    <ModalOverlay className={styles.overlay ?? ''} isOpen={isOpen} onOpenChange={(open) => !open && finish()}>
      <Modal className={styles.screen ?? ''}>
        {place && (
          <div aria-hidden="true" className={styles.marker} data-tour-marker="" style={place.marker} />
        )}
        <Dialog aria-label={text('tour-title')} style={place?.card} className={styles.card ?? ''}>
          <div key={current.detail} ref={words} className={styles.words} data-tour-text="" tabIndex={-1}>
            <p className={styles.number}>{text('tour-step', { step: index + 1, count: steps.length })}</p>
            <h2>{text(current.title)}</h2>
            <p>{text(current.detail)}</p>
          </div>
          <div className={styles.buttons}>
            {!last && <ActionButton onPress={finish}>{text('tour-end')}</ActionButton>}
            {index > 0 && <ActionButton onPress={back}>{text('tour-back')}</ActionButton>}
            <ActionButton main onPress={forward}>
              {text(last ? 'tour-finish' : 'tour-next')}
            </ActionButton>
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

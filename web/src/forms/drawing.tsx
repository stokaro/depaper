import { type KeyboardEvent, type PointerEvent, useEffect, useState } from 'react';
import { useLanguage } from '../text/language.tsx';
import {
  type Area,
  draw,
  type Handle,
  handles,
  move,
  type Point,
  point,
  resize,
  type Size,
  visible,
} from './area.ts';
import { atPage, type Form } from './form.ts';
import styles from './forms.module.css';

type Drag = {
  pointer: number;
  start: Point;
  box?: Area;
  original?: { index: number; area: Area; handle?: Handle };
};
const place = (box: Area, size: Size) => ({
  left: (100 * box.x) / size.width + '%',
  top: (100 * box.y) / size.height + '%',
  width: (100 * box.width) / size.width + '%',
  height: (100 * box.height) / size.height + '%',
});
export const color = (index: number) => 'var(--zone-' + (index % 8) + ')';

export function Drawing({
  form,
  size,
  page,
  pages,
  selected,
  pan,
  url,
  pick,
  add,
  setBox,
}: {
  form: Form;
  size: Size;
  page: number;
  pages: number;
  selected: number;
  pan: boolean;
  url: string | undefined;
  pick: (index: number) => void;
  add: (box: Area) => void;
  setBox: (index: number, box: Area) => void;
}) {
  const { text } = useLanguage();
  const [drag, dragging] = useState<Drag>();
  useEffect(() => {
    if (!drag) return;
    function cancel(event: globalThis.KeyboardEvent) {
      if (event.key !== 'Escape') return;
      event.stopPropagation();
      event.preventDefault();
      dragging(undefined);
    }
    window.addEventListener('keydown', cancel, true);
    return () => window.removeEventListener('keydown', cancel, true);
  }, [drag]);

  function start(event: PointerEvent<HTMLDivElement>) {
    if (pan || !event.isPrimary || event.button !== 0 || drag) return;
    const target = event.target as HTMLElement;
    const rectangle = target.closest<HTMLElement>('[data-zone]');
    const frame = event.currentTarget;
    const next: Drag = { pointer: event.pointerId, start: point(event, frame.getBoundingClientRect(), size) };
    if (rectangle) {
      const index = Number(rectangle.dataset.zone);
      const one = form.zones[index];
      if (!one) return;
      const handle = target.dataset.handle as Handle | undefined;
      next.original = { index, area: atPage(form, one, size), ...(handle && { handle }) };
      pick(index);
      rectangle.focus({ preventScroll: true });
    }
    frame.setPointerCapture(event.pointerId);
    dragging(next);
  }

  function boxAt(event: PointerEvent<HTMLDivElement>, step: Drag) {
    const to = point(event, event.currentTarget.getBoundingClientRect(), size);
    if (!step.original) return draw(step.start, to);
    const { area, handle } = step.original;
    const [dx, dy] = [to.x - step.start.x, to.y - step.start.y];
    if (!dx && !dy) return;
    return handle ? resize(area, handle, dx, dy, size) : move(area, dx, dy, size);
  }
  function change(event: PointerEvent<HTMLDivElement>, end = false) {
    if (drag?.pointer !== event.pointerId) return;
    const box = boxAt(event, drag);
    if (!end) {
      const { box: _, ...step } = drag;
      dragging(box ? { ...step, box } : step);
      return;
    }
    dragging(undefined);
    if (!box) return;
    if (drag.original) setBox(drag.original.index, box);
    else add(box);
  }
  function nudge(event: KeyboardEvent, index: number, area: Area) {
    const d = event.shiftKey ? 10 : 1;
    const dx = event.key === 'ArrowRight' ? d : event.key === 'ArrowLeft' ? -d : 0;
    const dy = event.key === 'ArrowDown' ? d : event.key === 'ArrowUp' ? -d : 0;
    if (!dx && !dy) return;
    event.preventDefault();
    pick(index);
    setBox(index, move(area, dx, dy, size));
  }
  return (
    <div
      className={styles.sheet}
      data-pan={pan}
      style={{ aspectRatio: size.width + '/' + size.height }}
      onPointerDown={start}
      onPointerMove={(event) => change(event)}
      onPointerUp={(event) => change(event, true)}
      onLostPointerCapture={() => dragging(undefined)}
      onPointerCancel={() => dragging(undefined)}
    >
      {url && <img src={url} draggable={false} alt={text('page-number', { page })} />}
      {form.zones.map((zone, index) => {
        if (!visible(zone.page, page, pages)) return null;
        const area = atPage(form, zone, size);
        const shown = drag?.original?.index === index && drag.box ? drag.box : area;
        return (
          <button
            // biome-ignore lint/suspicious/noArrayIndexKey: the drawing uses the list position throughout a drag, even for an unnamed zone
            key={index}
            data-zone={index}
            type="button"
            className={styles.rectangle}
            style={{ ...place(shown, size), borderColor: color(index) }}
            aria-label={text('forms-move', { name: zone.name })}
            aria-pressed={selected === index}
            onClick={() => pick(index)}
            onKeyDown={(event) => nudge(event, index, area)}
          >
            <span
              className={styles.caption}
              dir="auto"
              title={zone.name}
              style={{
                backgroundColor: color(index),
                ...(shown.y < 0.05 * size.height && { bottom: 'auto', top: 0 }),
              }}
            >
              {zone.name}
            </span>
            {selected === index &&
              handles.map((handle) => <span key={handle} data-handle={handle} aria-hidden="true" />)}
          </button>
        );
      })}
      {drag?.box && !drag.original && <div className={styles.outline} style={place(drag.box, size)} />}
    </div>
  );
}

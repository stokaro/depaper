import { type DragEvent, useState } from 'react';

/** Something that is not of this page has no such data, for example a file. */
const type = 'application/x-depaper-view';

export interface Target {
  id: number;
  side: 'before' | 'after';
}

/**
 * Moves the blocks with a mouse. The two buttons of each block do the same for the keyboard and for a finger. A list
 * of React Aria would take the keys and the focus of the lists inside of the blocks.
 */
export function useDrag(onDrop: (id: number, target: Target) => void) {
  const [dragged, setDragged] = useState<number>();
  const [target, setTarget] = useState<Target>();
  const end = () => {
    setDragged(undefined);
    setTarget(undefined);
  };
  const placeOf = (id: number, { clientY, currentTarget }: DragEvent): Target => {
    const { top, height } = currentTarget.getBoundingClientRect();
    return { id, side: clientY < top + height / 2 ? 'before' : 'after' };
  };
  return {
    dragged,
    target,
    /** For the handle of a block. */
    handle: (id: number) => ({
      draggable: true,
      onDragStart: (event: DragEvent) => {
        event.dataTransfer.setData(type, String(id));
        event.dataTransfer.effectAllowed = 'move';
        const block = event.currentTarget.closest('section');
        if (block) event.dataTransfer.setDragImage(block, 16, 16);
        setDragged(id);
      },
      onDragEnd: end,
    }),
    /** For the block itself. */
    place: (id: number) => ({
      onDragOver: (event: DragEvent) => {
        if (dragged === undefined || !event.dataTransfer.types.includes(type)) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = 'move';
        const next = placeOf(id, event);
        if (next.id !== target?.id || next.side !== target.side) setTarget(next);
      },
      onDrop: (event: DragEvent) => {
        if (dragged === undefined) return;
        // The end of a drag can get lost, for example with its block. The next thing that falls is something else then.
        if (event.dataTransfer.types.includes(type)) {
          event.preventDefault();
          if (dragged !== id) onDrop(dragged, placeOf(id, event));
        }
        end();
      },
    }),
  };
}

import type { Zoom } from './pdf-pages.ts';

export const zoomSteps = [25, 50, 75, 100, 150, 200, 300] as const;

/** The next fixed size in one direction, starting from the size that is visible now. */
export function nextZoom(percent: number, direction: 1 | -1): Zoom {
  const step =
    direction === 1
      ? zoomSteps.find((candidate) => candidate > percent + 0.5)
      : zoomSteps.findLast((candidate) => candidate < percent - 0.5);
  return `${(step ?? zoomSteps.at(direction === 1 ? -1 : 0) ?? 100) / 100}`;
}

import { describe, expect, it } from 'vitest';
import { crop, draw, move, point, resize, scale, visible } from './area.ts';

const page = { width: 600, height: 800 };
const box = { x: 100, y: 50, width: 70, height: 30 };

describe('a zone in pixels of the page', () => {
  it('starts under the pointer through zoom and scrolling', () => {
    const normal = point({ clientX: 120, clientY: 100 }, { ...page, left: 20, top: 50 }, page);
    const large = point(
      { clientX: 150, clientY: 50 },
      { width: 1200, height: 1600, left: -50, top: -50 },
      page,
    );
    expect(normal).toEqual({ x: 100, y: 50 });
    expect(large).toEqual(normal);
    expect(draw(normal, { x: 170, y: 80 })).toEqual(box);
    expect(draw({ x: 170, y: 80 }, normal)).toEqual(box);
    expect(draw({ x: 101, y: 80 }, normal)).toBeUndefined();
  });
  it('keeps the original size at an edge and clamps every resize handle', () => {
    expect(move(box, -200, 800, page)).toEqual({ ...box, x: 0, y: 770 });
    expect(resize(box, 'nw', 200, 400, page)).toEqual({ x: 168, y: 78, width: 2, height: 2 });
    expect(resize(box, 'e', 900, 500, page)).toEqual({ ...box, width: 500 });
    expect(resize(box, 'sw', -500, 950, page)).toEqual({ x: 0, y: 50, width: 170, height: 750 });
    expect(crop({ ...box, x: 599, width: 0 }, page)).toEqual({ ...box, x: 598, width: 2 });
  });
  it('scales positions and lengths separately from each zone source', () => {
    const small = { width: 300, height: 400 };
    expect(scale(box, page, small)).toEqual({ x: 50, y: 25, width: 35, height: 15 });
    expect(scale(box, page, page)).toEqual(box);
  });
  it('shows only this page and treats the last page separately', () => {
    expect(visible(-1, 1, 3)).toBe(false);
    expect(visible(-1, 3, 3)).toBe(true);
    expect(visible(null, 1, 3)).toBe(true);
    expect(visible(2, 3, 3)).toBe(false);
  });
});

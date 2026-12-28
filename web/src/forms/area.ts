/** Coordinates belong to the image returned by the server, independent of zoom. */
export interface Size {
  width: number;
  height: number;
}
export interface Point {
  x: number;
  y: number;
}
export type Area = Size & Point;
export const handles = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'] as const;
export type Handle = (typeof handles)[number];
const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(Math.round(value), max));

export const visible = (page: number | null, shown: number, pages: number) =>
  (page === -1 ? pages : (page ?? 1)) === shown;

/** Using the actual box also accounts for a smaller viewport and a scrolled page. */
export function point(
  event: Pick<PointerEvent, 'clientX' | 'clientY'>,
  box: Size & { left: number; top: number },
  page: Size,
): Point {
  return {
    x: clamp(((event.clientX - box.left) * page.width) / box.width, 0, page.width),
    y: clamp(((event.clientY - box.top) * page.height) / box.height, 0, page.height),
  };
}

export function draw(from: Point, to: Point): Area | undefined {
  const width = Math.abs(to.x - from.x);
  const height = Math.abs(to.y - from.y);
  if (width < 2 || height < 2) return;
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width, height };
}

export function crop(box: Area, page: Size): Area {
  const width = clamp(box.width, 2, page.width);
  const height = clamp(box.height, 2, page.height);
  return { width, height, x: clamp(box.x, 0, page.width - width), y: clamp(box.y, 0, page.height - height) };
}

export const move = (box: Area, dx: number, dy: number, page: Size): Area =>
  crop({ x: box.x + dx, y: box.y + dy, width: box.width, height: box.height }, page);

export function resize(box: Area, handle: Handle, dx: number, dy: number, page: Size): Area {
  const { x, y, width, height } = box;
  const left = handle.includes('w') ? clamp(x + dx, 0, x + width - 2) : x;
  const top = handle.includes('n') ? clamp(y + dy, 0, y + height - 2) : y;
  const right = handle.includes('e') ? clamp(x + width + dx, x + 2, page.width) : x + width;
  const bottom = handle.includes('s') ? clamp(y + height + dy, y + 2, page.height) : y + height;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/** Older templates can have a different image size for each zone. */
export function scale(box: Area, source: Size, page: Size): Area {
  const horizontal = page.width / source.width;
  const vertical = page.height / source.height;
  return crop(
    {
      x: box.x * horizontal,
      y: box.y * vertical,
      width: box.width * horizontal,
      height: box.height * vertical,
    },
    page,
  );
}

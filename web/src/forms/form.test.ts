import { describe, expect, it } from 'vitest';
import { atPage, blank, changes, fromPage, newZone, sourceOf, withZones } from './form.ts';

const first = blank(9);
const page = { width: 800, height: 1000 };
const zone = newZone('Invoice', page, 1, { x: 40, y: 100, width: 160, height: 20 }, 0);
const existing = {
  ...first,
  source_width: 800,
  source_height: 1000,
  zones: [zone],
  combine_formats: { title: '{Invoice}' },
};

describe('A form', () => {
  it('does not replace existing zone IDs or grants for a change of name', () => {
    expect(changes(existing, { ...existing, name: 'Forms' })).toEqual({ name: 'Forms' });
    expect(changes(existing, existing)).toEqual({});
  });
  it('sends a complete list, without formats for targets that disappeared', () => {
    const second = { ...zone, target: 'custom_field' as const, custom_field: 3 };
    const next = withZones(existing, [second]);
    expect(changes(existing, next)).toEqual({ combine_formats: {}, zones: [second] });
    expect(
      withZones({ ...existing, combine_formats: { title: '{Invoice}', '3': '{Other}' } }, [zone, second])
        .combine_formats,
    ).toEqual({ title: '{Invoice}', '3': '{Other}' });
  });
  it('uses the original size of a page until its rectangle changes', () => {
    const other = { width: 400, height: 500 };
    const legacy = { ...zone, zone_source_width: null, zone_source_height: null };
    expect(sourceOf(existing, legacy)).toEqual(page);
    const box = atPage(existing, legacy, other);
    expect(box).toEqual({ x: 20, y: 50, width: 80, height: 10 });
    expect(fromPage(legacy, box, other)).toMatchObject({
      zone_source_width: 400,
      zone_source_height: 500,
      ...box,
    });
  });
  it('does not log a change when an optional format has been cleared', () => {
    expect(changes(first, { ...first, combine_formats: { title: '' } })).toEqual({});
  });
});

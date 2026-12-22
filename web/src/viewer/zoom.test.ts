import { describe, expect, it } from 'vitest';
import { nextZoom } from './zoom.ts';

describe('the next zoom step', () => {
  it('goes to the neighbor of a fixed size', () => {
    expect([nextZoom(100, 1), nextZoom(100, -1)]).toEqual(['1.5', '0.75']);
  });

  it('starts from the visible size when it follows the window', () => {
    expect([nextZoom(131, 1), nextZoom(131, -1)]).toEqual(['1.5', '1']);
  });

  it('stops at the ends', () => {
    expect([nextZoom(300, 1), nextZoom(25, -1)]).toEqual(['3', '0.25']);
  });
});

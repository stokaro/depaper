import { expect, test } from 'vitest';
import { forgetOpened, lastOpened, noteOpened } from './place.ts';

test('the document of the way back stays until the list has shown it', () => {
  noteOpened(7);
  noteOpened(8);
  // React can call this for a render that it throws away.
  expect(lastOpened()).toBe(8);
  expect(lastOpened()).toBe(8);
  forgetOpened();
  expect(lastOpened()).toBeUndefined();
});

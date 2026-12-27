import { afterEach, expect, it, vi } from 'vitest';
import { keptNotices, LiveText, notify, popups, removeNotice, showNotices } from './store.ts';

const shown = () => popups.visibleToasts.map(({ content }) => content);

afterEach(() => {
  showNotices(false);
  removeNotice();
  popups.clear();
});

it('shows no popups while the bell is open and marks new entries as seen', () => {
  notify({ kind: 'alarm', text: 'Previous error' });
  showNotices(true);
  notify({ kind: 'good', text: 'Saved' });
  notify({ kind: 'alarm', text: 'New error' });
  expect(shown()).toEqual([]);
  expect(keptNotices().map(({ text, isSeen }) => [text, isSeen])).toEqual([
    ['New error', true],
    ['Previous error', true],
  ]);
});

it('three newest popups are visible without losing the kept notices', () => {
  for (const text of ['One', 'Two', 'Three', 'Four', 'Five']) notify({ kind: 'alarm', text });
  expect(shown().map(({ text }) => text)).toEqual(['Five', 'Four', 'Three']);
  expect(keptNotices()).toHaveLength(5);
});

it('a notice that is taken back once goes away from the popups and from the list', () => {
  const run = vi.fn();
  notify({ kind: 'good', text: 'Deleted', undo: { text: 'Undo', run } }, { isKept: true });
  notify({ kind: 'info', text: 'Another one' }, { isKept: true });
  // The list has the same button as the popup.
  keptNotices()
    .find(({ text }) => text === 'Deleted')
    ?.undo?.run();
  expect(run).toHaveBeenCalledOnce();
  expect(shown().map(({ text }) => text)).toEqual(['Another one']);
  expect(keptNotices().map(({ text }) => text)).toEqual(['Another one']);
});

it('a notice about work that goes on leaves the list with its end, and a result stays', () => {
  const endWork = notify({ kind: 'info', text: 'At work' }, { isKept: true, stays: true });
  const closeResult = notify({ kind: 'good', text: 'Done' }, { isKept: true });
  endWork();
  closeResult();
  expect(shown()).toEqual([]);
  expect(keptNotices().map(({ text }) => text)).toEqual(['Done']);
});

it('a live text tells its listeners, until they stop', () => {
  const text = new LiveText('1 of 3');
  const heard: string[] = [];
  const stop = text.subscribe(() => heard.push(text.current()));
  text.set('2 of 3');
  stop();
  text.set('3 of 3');
  expect(heard).toEqual(['2 of 3']);
  expect(text.current()).toBe('3 of 3');
});

it('a live text is spoken a few times, also when it changes a hundred times', () => {
  const text = new LiveText('0 of 100');
  const spoken: string[] = [];
  text.subscribe(() => text.spoken() && spoken.push(text.spoken()));
  for (let done = 1; done <= 100; done += 1) text.set(`${done} of 100`, done / 100);
  expect(spoken).toEqual(['25 of 100', '50 of 100', '75 of 100']);
  expect(text.spoken()).toBe('');
});

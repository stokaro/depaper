import { describe, expect, it } from 'vitest';
import { type KeyPress, KeyRegistry, keyOf, TextFlow } from './registry.ts';

const pc = { isMac: false, isMirrored: false };
const mac = { isMac: true, isMirrored: false };
const press = (key: string, more: Partial<KeyPress> = {}): KeyPress => ({
  key,
  code: '',
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  getModifierState: () => false,
  ...more,
});
const withAltGr = (key: string, code: string) =>
  press(key, { code, getModifierState: (name) => name === 'AltGraph' });

describe('a pressed key', () => {
  it.each([
    ['a letter', press('d'), 'd'],
    ['a letter with Caps Lock', press('D'), 'd'],
    ['a letter with Shift', press('D', { shiftKey: true }), undefined],
    ['a letter with Alt', press('d', { altKey: true }), undefined],
    ['a letter with the Windows key', press('d', { metaKey: true }), undefined],
    ['Ctrl and a letter', press('s', { ctrlKey: true }), 'Mod+s'],
    ['Ctrl, Shift and a letter', press('S', { ctrlKey: true, shiftKey: true }), 'Mod+Shift+s'],
    ['a question mark with Shift', press('?', { shiftKey: true }), '?'],
    ['a sign with AltGr', press('/', { ctrlKey: true, altKey: true }), '/'],
    ['the Arabic question mark', press('؟', { shiftKey: true }), '?'],
    ['the slash of a Hungarian keyboard', withAltGr('/', 'KeyQ'), '/'],
    ['another letter with AltGr', withAltGr('ð', 'KeyD'), undefined],
    ['the same letter with AltGr', withAltGr('d', 'KeyD'), undefined],
    ['a letter of a Russian keyboard', press('в', { code: 'KeyD' }), 'd'],
    ['a letter that English does not have', press('ö', { code: 'Semicolon' }), undefined],
    ['an arrow', press('ArrowRight'), undefined],
    ['Ctrl and an arrow', press('ArrowRight', { ctrlKey: true }), 'Mod+Forward'],
    ['Ctrl, Shift and an arrow', press('ArrowRight', { ctrlKey: true, shiftKey: true }), undefined],
    ['Ctrl and Enter', press('Enter', { ctrlKey: true }), 'Mod+Enter'],
    ['Enter', press('Enter'), undefined],
    ['Escape', press('Escape'), 'Escape'],
    ['Escape with Shift', press('Escape', { shiftKey: true }), undefined],
    ['a digit', press('1'), undefined],
    ['Ctrl alone', press('Control', { ctrlKey: true }), undefined],
  ])('is known: %s', (_, event, expected) => {
    expect(keyOf(event, pc)).toBe(expected);
  });

  it('needs Cmd on a Mac', () => {
    expect(keyOf(press('s', { metaKey: true }), mac)).toBe('Mod+s');
    expect(keyOf(press('s', { ctrlKey: true }), mac)).toBeUndefined();
    expect(keyOf(press('ArrowLeft', { metaKey: true }), mac)).toBe('Mod+Back');
  });

  it('leads in the direction of reading', () => {
    const mirrored = { isMac: false, isMirrored: true };
    expect(keyOf(press('ArrowRight', { ctrlKey: true }), mirrored)).toBe('Mod+Back');
    expect(keyOf(press('ArrowLeft', { ctrlKey: true }), mirrored)).toBe('Mod+Forward');
  });
});

describe('the keys that work now', () => {
  const action = (key: 'a' | 'b' | 'h', meaning = '') => ({ key, meaning, run: () => {} });

  it('begin with the ones of the page, and parts with one name are one group', () => {
    const keys = new KeyRegistry();
    keys.add('everywhere', () => ({ name: 'Everywhere', actions: [action('h')] }));
    keys.add('page', () => ({ name: 'List', actions: [action('a')] }));
    const remove = keys.add('page', () => ({ name: 'List', actions: [action('b')] }));
    keys.add('page', () => ({ name: 'Empty', actions: [] }));
    const shown = () => keys.list().map(({ name, actions }) => [name, actions.map(({ key }) => key).join()]);
    expect(shown()).toEqual([
      ['List', 'a,b'],
      ['Everywhere', 'h'],
    ]);
    remove();
    expect(shown()[0]).toEqual(['List', 'a']);
  });

  it('do what the page wants if both want one', () => {
    const keys = new KeyRegistry();
    keys.add('everywhere', () => ({ name: 'Everywhere', actions: [action('h', 'dashboard')] }));
    keys.add('page', () => ({ name: 'Page', actions: [action('h', 'help')] }));
    expect(keys.find('h')?.meaning).toBe('help');
    expect(keys.find('a')).toBeUndefined();
    // While the page goes away, only the others work.
    expect(keys.find('h', ['everywhere'])?.meaning).toBe('dashboard');
  });
});

describe('a letter after another one', () => {
  const at = (timeStamp: number, key: string) => ({ ...press(key), timeStamp });

  it('is text as long as somebody types, also when the field is gone', () => {
    const text = new TextFlow();
    expect(text.takes(at(0, 'a'), false)).toBe(false);
    expect(text.takes(at(100, 'a'), true)).toBe(true);
    expect(text.takes(at(400, ' '), false)).toBe(true);
    expect(text.takes(at(450, 'Shift'), false)).toBe(false);
    expect(text.takes(at(900, 'D'), false)).toBe(true);
    expect(text.takes(at(2000, 'd'), false)).toBe(false);
  });

  it('is a key when Escape or Enter has ended the text, and with Ctrl', () => {
    const text = new TextFlow();
    text.takes(at(0, 'a'), true);
    expect(text.takes({ ...at(50, 's'), ctrlKey: true }, true)).toBe(false);
    expect(text.takes(at(100, 'Escape'), true)).toBe(false);
    expect(text.takes(at(150, 'd'), false)).toBe(false);
  });
});

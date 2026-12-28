import { expect, test } from 'vitest';
import { stateOf } from './state.ts';
import type { Configuration } from './table.ts';

type InUse = Configuration['settings_in_use'][string];

const variable = 'PAPERLESS_OCR_LANGUAGE';
const state = (inUse: Partial<InUse>, more: Partial<Configuration> = {}) =>
  stateOf(
    {
      language: null,
      user_args: null,
      externally_configured_variables: [],
      settings_in_use: {
        language: { variable, has_effect: true, source: 'default', value: 'eng', ...inUse },
      },
      ...more,
    } as unknown as Configuration,
    'language',
  );
const outside = { externally_configured_variables: [variable] };

test('a value comes from the page, the environment or the default', () => {
  expect(state({})).toMatchObject({ from: 'default', isSetOutside: false, isIgnored: false });
  expect(state({ source: 'environment' }, outside)).toMatchObject({ from: 'outside', isSetOutside: true });
  expect(state({ source: 'configuration' }, { ...outside, language: 'fra' })).toMatchObject({
    from: 'here',
    isSetOutside: true,
    isIgnored: false,
  });
});

test('an option wins over the setting, wherever it comes from', () => {
  expect(state({ source: 'user_args' }).from).toBe('options-outside');
  expect(state({ source: 'user_args' }, { user_args: '{"language": "ita"}' }).from).toBe('options');
});

test('a value that nobody can use is named', () => {
  expect(state({ source: 'default' }, outside)).toMatchObject({ isWrongOutside: true, isSetOutside: false });
  expect(state({ source: 'environment' }, { ...outside, language: 'x y' }).isIgnored).toBe(true);
});

test('a setting without an effect has only its variable', () => {
  expect(state({ has_effect: false, source: null, value: null }, { ...outside, language: 'x' })).toEqual({
    variable,
    from: undefined,
    value: null,
    isSetOutside: true,
    isWrongOutside: false,
    isIgnored: false,
  });
});

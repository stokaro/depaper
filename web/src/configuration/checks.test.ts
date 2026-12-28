import { expect, test } from 'vitest';
import type { Translate } from '../text/catalog.ts';
import { isMask, problemOf } from './checks.ts';
import type { Setting } from './table.ts';

const words = { text: ((id: string) => id) as unknown as Translate, number: String };
const check = (name: Setting, value: unknown) => problemOf(name, value, words);

test('options and a mapping need a JSON object', () => {
  for (const typed of ['{bad', '{', "{'deskew': true}", '{"a": 1,}']) {
    expect(check('user_args', typed), typed).toBe('config-json-wrong');
  }
  for (const typed of ['[]', '1', 'null', '"text"']) {
    expect(check('user_args', typed), typed).toBe('config-json-object');
  }
  expect(check('user_args', ' {"deskew": true, "jobs": 2} ')).toBeUndefined();
  expect(check('barcode_tag_mapping', '{"TAG:(.*)": 1}')).toBe('config-json-texts');
  expect(check('barcode_tag_mapping', '{"TAG:(.*)": "a"}')).toBeUndefined();
});

test('a number has its limits', () => {
  expect(check('pages', 0)).toBe('config-from');
  expect(check('pages', 1)).toBeUndefined();
  expect(check('image_dpi', 9600)).toBeUndefined();
  expect(check('image_dpi', 9601)).toBe('config-between');
  expect(check('rotate_pages_threshold', -0.5)).toBe('config-from');
});

test('nothing and a text that is no number yet are no problem here', () => {
  expect(check('pages', null)).toBeUndefined();
  expect(check('pages', { typed: '1x' })).toBeUndefined();
  expect(check('user_args', null)).toBeUndefined();
});

test('only asterisks are the mask of a secret', () => {
  expect(isMask('**********')).toBe(true);
  for (const value of ['', '*a*', null]) expect(isMask(value)).toBe(false);
});

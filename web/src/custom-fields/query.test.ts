import { describe, expect, test } from 'vitest';
import {
  blank,
  changeField,
  changeOperator,
  fieldFilters,
  operators,
  optionFor,
  readGroup,
  relative,
  writeGroup,
} from './query.ts';

describe('the custom field filter', () => {
  test('matches a stored choice by ID before looking at labels', () => {
    const options = [
      { id: 'one', label: 'two' },
      { id: 'two', label: 'Paid' },
    ];
    expect(optionFor(options, 'two')).toBe(options[1]);
    expect(optionFor(options, 'Paid')).toBe(options[1]);
    expect(optionFor(options, 'gone')).toBeUndefined();
  });
  test('keeps an incomplete draft away from the server and removes an empty filter', () => {
    const group = blank();
    expect(writeGroup(group)).toBeUndefined();
    expect(writeGroup({ ...group, items: [] })).toBe('');
    const line = changeField({ key: 1, field: null, op: 'exists', value: true }, 8, 'monetary');
    expect(writeGroup({ ...group, items: [line] })).toBe('["OR",[[8,"exists",true]]]');
    const amount = changeOperator(line, 'gte');
    expect(writeGroup({ ...group, items: [amount] })).toBeUndefined();
    const paid = { key: 3, field: 4, op: 'exact', value: false };
    const all = { ...group, join: 'AND' as const, items: [{ ...amount, value: '12.50' }, paid] };
    expect(writeGroup(all)).toBe('["AND",[[8,"gte","12.50"],[4,"exact",false]]]');
    for (const value of ['', null, [], { typed: '1,' }])
      expect(writeGroup({ ...all, items: [paid, { ...amount, value }] })).toBeUndefined();
    expect(changeField({ ...amount, value: '12.50' }, 4, 'boolean')).toEqual({
      key: 1,
      field: 4,
      op: 'exists',
      value: true,
    });
    expect(changeField(paid, 6, 'date').value).toBeNull();
  });

  test('keeps old views intact and joins independent parameters with AND', () => {
    const filters = { custom_fields__id__in: '2,5', custom_fields__id__all: '8, 3', tag: '6' };
    const choice = fieldFilters(filters);
    expect(choice.names.sort()).toEqual(['custom_fields__id__all', 'custom_fields__id__in']);
    expect(JSON.parse(choice.query)).toEqual([
      'AND',
      [
        [
          'AND',
          [
            [8, 'exists', true],
            [3, 'exists', true],
          ],
        ],
        [
          'OR',
          [
            [2, 'exists', true],
            [5, 'exists', true],
          ],
        ],
      ],
    ]);
    const one = fieldFilters({ custom_fields__id__in: '3' });
    expect(one.query).toBe('["OR",[[3,"exists",true]]]');
    const plus = fieldFilters({ custom_fields__id__all: '7', custom_field_query: '[1,"exact","a"]' });
    expect(JSON.parse(plus.query)).toEqual([
      'AND',
      [
        ['AND', [[7, 'exists', true]]],
        [1, 'exact', 'a'],
      ],
    ]);
    const invalid = '[4,"exists",true],[2,"exact",false]';
    expect(fieldFilters({ custom_fields__id__in: '1', custom_field_query: invalid })).toEqual({
      names: ['custom_field_query'],
      query: invalid,
    });
    expect(fieldFilters({ custom_fields__id__in: 'not an ID' }).names).toEqual([]);
  });

  test('preserves deep queries, field names, unknown operators and each part of a NOT', () => {
    let source = '["AND",[[99,"in",["tea","coffee"]],["Created","month__exact",4],[2,"contains",[9,8]]]]';
    for (let count = 0; count < 5; count++) source = `["NOT",${source}]`;
    const roundTrip = (text: string) => {
      const group = readGroup(text);
      return group && writeGroup(group);
    };
    expect(roundTrip(source)).toBe(source);
    expect(roundTrip('["or",[[9,"isnull",false]]]')).toBe('["OR",[[9,"isnull",false]]]');
    expect(roundTrip('[1,"exact","a"]')).toBe('["OR",[[1,"exact","a"]]]');
    for (const wrong of ['{', '[]', '["OR",[]]', '["NOT",[]]', '["AND",[1,2]]'])
      expect(readGroup(wrong)).toBeUndefined();
  });

  test('uses the operators of the data type and a date relative to the day of the server', () => {
    expect(operators('longtext')).toEqual(['exists', 'isnull', 'icontains']);
    expect(operators('monetary')).toEqual([
      'exists',
      'isnull',
      'exact',
      'icontains',
      'gt',
      'gte',
      'lt',
      'lte',
    ]);
    expect(operators('select')).toEqual(['exists', 'isnull', 'exact', 'in']);
    expect(operators('documentlink')).toEqual(['exists', 'isnull', 'contains']);
    expect(operators('date')).toEqual(['exists', 'isnull', 'exact', 'gte', 'lte']);
    expect(relative('30 days ago')).toEqual({ direction: 'past', count: 30, unit: 'days' });
    expect(relative('in 1 month')).toEqual({ direction: 'future', count: 1, unit: 'months' });
    expect(relative('2026-03-01')).toBeUndefined();
  });
});

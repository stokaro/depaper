import { describe, expect, it } from 'vitest';
import { filtersFrom } from '../documents/list-address.ts';
import { areSame, leavingRules, type Rule, readRules, withoutRule, writeRules } from './rules.ts';

const rule = (rule_type: number, value: string | null): Rule => ({ rule_type, value });
const read = (...rules: Rule[]) => readRules(rules).filters;

/** Each number with a value, its filter, and the rule that a new client writes for it. */
const table: [type: number, value: string | null, filter: string, written?: Rule][] = [
  [0, 'invoice', 'title_search=invoice', rule(48, 'invoice')],
  [1, 'paid', 'content__icontains=paid'],
  [2, '17', 'archive_serial_number=17'],
  [3, '5', 'correspondent__id=5', rule(26, '5')],
  [3, null, 'correspondent__isnull=true'],
  [3, '-1', 'correspondent__isnull=false'],
  [4, '5', 'document_type__id=5', rule(28, '5')],
  [4, null, 'document_type__isnull=true'],
  [4, '-1', 'document_type__isnull=false'],
  [5, 'true', 'is_in_inbox=true'],
  [6, '22', 'tags__id__all=22'],
  [7, 'false', 'is_tagged=false'],
  [8, '2024-03-01', 'created__date__lte=2024-02-29', rule(43, '2024-02-29')],
  [9, '2024-05-01', 'created__date__gte=2024-05-02', rule(44, '2024-05-02')],
  [10, '2024', 'created__year=2024'],
  [11, '5', 'created__month=5'],
  [12, '31', 'created__day=31'],
  [13, '2024-01-01', 'added__date__lte=2023-12-31', rule(45, '2023-12-31')],
  [14, '2023-12-31', 'added__date__gte=2024-01-01', rule(46, '2024-01-01')],
  [15, '2024-05-01', 'modified__date__lt=2024-05-01'],
  [16, '2024-05-01', 'modified__date__gt=2024-05-01'],
  [17, '22', 'tags__id__none=22'],
  [18, 'true', 'archive_serial_number__isnull=true'],
  [19, 'invoice', 'text=invoice', rule(49, 'invoice')],
  [20, 'created:[-1 month to now]', 'query=created:[-1 month to now]'],
  [22, '22', 'tags__id__in=22', rule(6, '22')],
  [23, '10', 'archive_serial_number__gt=10'],
  [24, '10', 'archive_serial_number__lt=10'],
  [25, '5', 'storage_path__id=5', rule(30, '5')],
  [25, null, 'storage_path__isnull=true'],
  [25, '-1', 'storage_path__isnull=false'],
  [26, '5', 'correspondent__id__in=5'],
  [27, '5', 'correspondent__id__none=5'],
  [28, '5', 'document_type__id__in=5'],
  [29, '5', 'document_type__id__none=5'],
  [30, '5', 'storage_path__id__in=5'],
  [31, '5', 'storage_path__id__none=5'],
  [32, '3', 'owner__id=3', rule(33, '3')],
  [33, '3', 'owner__id__in=3'],
  [34, 'true', 'owner__isnull=true'],
  [35, '3', 'owner__id__none=3'],
  [36, 'K-1', 'custom_fields__icontains=K-1'],
  [37, '3', 'shared_by__id=3'],
  [38, '9', 'custom_fields__id__all=9'],
  [39, '9', 'custom_fields__id__in=9'],
  [40, '9', 'custom_fields__id__none=9'],
  [41, 'true', 'has_custom_fields=true'],
  [42, '["AND",[[9,"exists","true"]]]', 'custom_field_query=["AND",[[9,"exists","true"]]]'],
  [43, '2024-05-01', 'created__date__lte=2024-05-01'],
  [44, '2024-05-01', 'created__date__gte=2024-05-01'],
  [45, '2024-05-01', 'added__date__lte=2024-05-01'],
  [46, '2024-05-01', 'added__date__gte=2024-05-01'],
  [47, 'application/pdf', 'mime_type=application/pdf'],
  [48, 'invoice', 'title_search=invoice'],
  [49, 'invoice', 'text=invoice'],
  [50, 'false', 'has_duplicates=false'],
];
const older = [8, 9, 13, 14];
/** The list does not have this filter yet (#208). */
const waiting = [rule(21, '12')];

const asFilters = (text: string): Record<string, string> => {
  const [name = '', ...value] = text.split('=');
  return { [name]: value.join('=') };
};

it('the tests know every number', () => {
  const known = new Set([...table.map(([type]) => type), ...waiting.map(({ rule_type }) => rule_type)]);
  expect([...known].sort((one, other) => one - other)).toEqual(Array.from({ length: 51 }, (_, type) => type));
});

describe.each(table)('rule %i with the value %j', (type, value, filter, written) => {
  const own = rule(type, value);
  const filters = asFilters(filter);

  it('is the filter of the list', () => {
    expect(readRules([own])).toMatchObject({ filters, unusable: [] });
    // The address of the list takes it as it is.
    expect(filtersFrom(new URLSearchParams(filters))).toEqual(filters);
  });

  it('stays as it is when nothing has changed, and when another filter changes', () => {
    const same = older.includes(type) ? (written as Rule) : own;
    expect(writeRules(filters, [own])).toEqual([same]);
    const tag = asFilters(type === 17 ? 'tags__id__all=1' : 'tags__id__none=1');
    expect(writeRules({ ...tag, ...filters }, [own])).toEqual([same, rule(type === 17 ? 6 : 17, '1')]);
  });

  it('comes from the filter of a new view, and means the same', () => {
    const rules = writeRules(filters);
    expect(rules).toEqual([written ?? own]);
    expect(areSame(read(...rules), filters)).toBe(true);
    expect(withoutRule(filters)).toEqual([]);
  });

  it('goes away with its filter', () => {
    expect(writeRules({}, [own])).toEqual([]);
  });
});

describe('several rules', () => {
  it('of one type are one list', () => {
    expect(read(rule(6, '22'), rule(6, '30'))).toEqual({ tags__id__all: '22,30' });
  });

  it('of one type without a list: the last one counts, and the others go with it', () => {
    const rules = [rule(3, '5'), rule(5, 'true'), rule(3, null)];
    expect(read(...rules)).toEqual({ is_in_inbox: 'true', correspondent__isnull: 'true' });
    expect(writeRules(read(...rules), rules)).toEqual(rules);
    expect(writeRules({ is_in_inbox: 'true' }, rules)).toEqual([rule(5, 'true')]);
  });

  it('of an older and a newer type must all be true', () => {
    expect(read(rule(8, '2024-03-10'), rule(43, '2024-03-05'))).toEqual({ created__date__lte: '2024-03-05' });
    expect(read(rule(9, '2024-03-10'), rule(44, '2024-03-05'))).toEqual({ created__date__gte: '2024-03-11' });
    expect(read(rule(0, 'invoice'), rule(48, 'car'))).toEqual({ title_search: 'invoice car' });
  });

  it.each([
    [8, '2024-03-10', 43, '2024-05-20'],
    [9, '2024-05-02', 44, '2024-02-29'],
    [13, '2024-03-10', 45, '2024-05-20'],
    [14, '2024-05-02', 46, '2024-02-29'],
  ])(
    'of the types %i and %s keep both numbers, because of two equal ones only the last counts',
    (older, day, newer, other) => {
      for (const rules of [
        [rule(older, day), rule(newer, other)],
        [rule(newer, other), rule(older, day)],
        // The list cannot use the newer one here, and the older one still counts.
        [rule(older, day), rule(newer, 'soon')],
      ]) {
        const { filters } = readRules(rules);
        const saved = writeRules({ ...filters, is_tagged: 'true' }, rules);
        expect(saved).toEqual([...rules, rule(7, 'true')]);
        expect(readRules(saved).filters).toEqual({ ...filters, is_tagged: 'true' });
      }
    },
  );

  it('keep their places, and a changed filter comes to the place of the old one', () => {
    const rules = [rule(26, '1'), rule(6, '5'), rule(47, 'text/plain'), rule(6, '7')];
    const filters = { ...read(...rules), tags__id__all: '5,7,8' };
    expect(writeRules(filters, rules)).toEqual([
      rule(26, '1'),
      rule(6, '5'),
      rule(6, '7'),
      rule(6, '8'),
      rule(47, 'text/plain'),
    ]);
  });

  it('that name something deleted stay when the same filter changes', () => {
    const rules = [rule(6, '999'), rule(6, '5')];
    expect(writeRules({ tags__id__all: '999,5,8' }, rules)).toEqual([
      rule(6, '999'),
      rule(6, '5'),
      rule(6, '8'),
    ]);
  });
});

describe('a rule that the list cannot use', () => {
  const unusable = [
    ...waiting,
    rule(51, 'something new'),
    rule(2, 'not a number'),
    rule(9, '2024-02-30'),
    rule(6, '5,six'),
    ...['x', '["x"]', '["AND",[]]', '["XOR",[[1,"exists",true]]]', '["NOT",[1,2,3]]'].map((query) =>
      rule(42, query),
    ),
  ];

  it.each(unusable)('stays with $rule_type and $value, whatever else changes', (own) => {
    const rules = [rule(6, '5'), own];
    const { filters, unusable } = readRules(rules);
    expect(filters).toEqual({ tags__id__all: '5' });
    expect(unusable).toEqual([1]);
    expect(writeRules(filters, rules)).toEqual(rules);
    expect(writeRules({ correspondent__id__in: '3' }, rules)).toEqual([own, rule(26, '3')]);
    expect(writeRules({}, rules)).toEqual([own]);
    expect(writeRules(filters, rules, [1])).toEqual([rule(6, '5')]);
  });

  it('is also one of two searches, because the list takes only one', () => {
    const rules = [rule(48, 'invoice'), rule(49, 'car')];
    expect(readRules(rules)).toMatchObject({ filters: { text: 'car' }, unusable: [0] });
    expect(writeRules({ text: 'car' }, rules)).toEqual(rules);
    expect(leavingRules({ text: 'car' }, rules, [])).toEqual([]);
    // It must not begin to filter when the user takes the other one away, and the page can say it before.
    expect(writeRules({}, rules)).toEqual([]);
    expect(leavingRules({}, rules, [])).toEqual([0]);
    expect(leavingRules({}, rules, [0])).toEqual([]);
  });

  it('joins the owners of shared documents', () => {
    const rules = [rule(37, '3'), rule(37, '4')];
    const filters = { shared_by__id: '3,4' };
    expect(readRules(rules)).toMatchObject({ filters, unusable: [] });
    expect(writeRules(filters)).toEqual(rules);
  });

  it.each(['True', '', null, 'perhaps', '0'])(
    'is not a yes/no rule with %o: it means "no" and stays',
    (value) => {
      const rules = [rule(7, value)];
      expect(readRules(rules)).toMatchObject({ filters: { is_tagged: 'false' }, unusable: [] });
      expect(writeRules({ is_tagged: 'false', text: 'car' }, rules)).toEqual([...rules, rule(49, 'car')]);
    },
  );

  it('is not one without a value. It filters nothing, and stays', () => {
    const rules = [rule(48, ''), rule(20, null), rule(6, '  ')];
    expect(readRules(rules)).toMatchObject({ filters: {}, unusable: [] });
    expect(writeRules({ is_tagged: 'true' }, rules)).toEqual([...rules, rule(7, 'true')]);
  });
});

describe('a filter that no rule has', () => {
  it.each([
    ['created__gte=2024-05-01', [rule(44, '2024-05-01')]],
    ['created__gt=2024-05-01', [rule(44, '2024-05-02')]],
    ['created__date__lt=2024-05-01', [rule(43, '2024-04-30')]],
    ['added__date__gt=2024-05-01', [rule(46, '2024-05-02')]],
    ['modified__date__gte=2024-05-01', [rule(16, '2024-04-30')]],
    ['modified__date__lte=2024-12-31', [rule(15, '2025-01-01')]],
    ['archive_serial_number__gte=5', [rule(23, '4')]],
    ['archive_serial_number__lte=5', [rule(24, '6')]],
    ['tags__id=5', [rule(6, '5')]],
    ['owner__id=5', [rule(33, '5')]],
  ])('is another one with the same meaning: %s', (filter, rules) => {
    expect(writeRules(asFilters(filter))).toEqual(rules);
    expect(areSame(read(...rules), asFilters(filter))).toBe(true);
  });

  it.each([
    'title__istartswith=a',
    'title__icontains=a',
    'title_content=a',
    'original_filename__icontains=scan',
    'id__in=1,2',
    'added__gt=2024-05-01T10:00:00Z',
    'modified__year=2024',
    'tags__name__icontains=a',
    // The list refuses these values itself.
    'archive_serial_number=abc',
    'created__date__gte=2024-02-30',
    `query=${'a'.repeat(256)}`,
  ])('is named, and is not in the rules: %s', (filter) => {
    const filters = { ...asFilters(filter), is_tagged: 'true' };
    expect(withoutRule(filters)).toEqual([filter.split('=')[0]]);
    expect(writeRules(filters)).toEqual([rule(7, 'true')]);
  });

  it('is one with another filter of the same kind, if one rule can say both', () => {
    const both = { created__gte: '2024-05-01', created__date__gt: '2024-05-05' };
    expect(writeRules(both)).toEqual([rule(44, '2024-05-06')]);
    const people = { correspondent__id: '3', correspondent__id__in: '3,4' };
    expect(writeRules(people)).toEqual([rule(26, '3')]);
    expect(withoutRule({ correspondent__id: '3', correspondent__id__in: '4' })).toEqual([]);
  });

  it.each([
    ['correspondent', 3, 26],
    ['document_type', 4, 28],
    ['storage_path', 25, 30],
    ['owner', 32, 33],
  ] as const)('keeps both %s rules until a new choice replaces them', (name, single, many) => {
    const rules = [rule(single, '3'), rule(many, '4')];
    const filters = read(...rules);
    expect(withoutRule(filters)).toEqual([]);
    expect(writeRules(filters, rules)).toEqual(rules);
    expect(writeRules(filters)).toEqual(rules);
    expect(writeRules({ [`${name}__id__in`]: '5' }, rules)).toEqual([rule(many, '5')]);
  });
});

describe('two filters are the same', () => {
  it.each([
    ['tags__id__all=5,7', 'tags__id__all=7,5', true],
    ['tags__id__in=5', 'tags__id__all=5', true],
    ['tags__id__in=5,7', 'tags__id__all=5,7', false],
    ['correspondent__id=5', 'correspondent__id__in=5', true],
    ['created__date__gte=2024-05-02', 'created__date__gt=2024-05-01', true],
    ['title_search=a', 'text=a', false],
    ['id__in=1,2', 'id__in=1,3', false],
    ['id__in=1,2', 'id__in=1,2', true],
  ])('%s and %s: %s', (one, other, expected) => {
    expect(areSame(asFilters(one), asFilters(other))).toBe(expected);
  });
});

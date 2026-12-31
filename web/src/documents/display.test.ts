import { describe, expect, it, vi } from 'vitest';
import { fieldIds, fields, readDisplay } from './display.ts';

vi.mock('../address.ts', () => ({ basePath: '/' }));
vi.mock('../start/app.tsx', () => ({}));
vi.mock('../pages/table.ts', () => ({}));

describe('the remembered display', () => {
  const standard = { form: 'smallCards', fields: {}, list: '' };

  it('offers the stored columns in their display order', () => {
    expect(Object.keys(fields)).toEqual(fieldIds);
  });

  it('starts with small cards', () => {
    expect(readDisplay(null)).toEqual(standard);
  });

  it('leaves out what it does not know', () => {
    const stored = { form: 'poster', fields: { owner: false, nonsense: true, title: 'yes' }, list: 7 };
    expect(readDisplay(JSON.stringify(stored))).toEqual({ ...standard, fields: { owner: false } });
    expect(readDisplay('not JSON')).toEqual(standard);
    expect(readDisplay('null')).toEqual(standard);
  });

  it('keeps the form, the fields and the address', () => {
    const fields = { added: true, custom_field_12: true };
    const stored = { form: 'table', fields, list: '?sort=title' };
    expect(readDisplay(JSON.stringify(stored))).toEqual(stored);
  });
});

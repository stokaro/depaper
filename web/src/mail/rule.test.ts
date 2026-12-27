import { describe, expect, it } from 'vitest';
import { accountChange, firstAccount, needsPassword, portAfter } from './account.ts';
import {
  actions,
  correspondents,
  emptiesFolder,
  emptyingOf,
  firstRule,
  hasNoDate,
  missingIn,
  ruleChange,
  scopes,
  takesFiles,
  takesMail,
} from './rule.ts';

describe('a mail account', () => {
  it('gets the usual port with another encryption, unless the user has chosen one', () => {
    expect(portAfter(993, 2, 3)).toBe(143);
    expect(portAfter(143, 3, 2)).toBe(993);
    expect(portAfter(143, 1, 3)).toBe(143);
    expect(portAfter(1143, 2, 1)).toBe(1143);
    expect(portAfter(null, 2, 1)).toBe(143);
  });

  it('needs its password again for another server, port or encryption', () => {
    const stored = { ...firstAccount, name: 'Home', imap_server: 'imap.example.org' };
    expect(needsPassword(undefined, stored)).toBe(true);
    expect(needsPassword(stored, { ...stored, name: 'Office', username: 'other' })).toBe(false);
    for (const change of [
      { imap_server: 'imap.example.com' },
      { imap_port: 143 },
      { imap_security: 3 as const },
    ])
      expect(needsPassword(stored, { ...stored, ...change })).toBe(true);
    expect(needsPassword(stored, { ...stored, imap_port: 143, password: 'new' })).toBe(false);
  });

  it('keeps the stored password when the field stays empty', () => {
    expect(accountChange({ name: 'Home', password: '' })).toEqual({ name: 'Home' });
    expect(accountChange({ password: 'new' })).toEqual({ password: 'new' });
    expect(accountChange({ imap_port: null })).toEqual({});
  });
});

describe('a mail rule', () => {
  it('asks again if another edit changes which mailbox or messages are affected', () => {
    const before = { ...firstRule, account: 1, action: actions.delete, consumption_scope: scopes.mail };
    for (const change of [
      { account: 2 },
      { folder: 'Receipts' },
      { maximum_age: 0 },
      { filter_attachment_filename_include: '*.pdf' },
      { filter_attachment_filename_exclude: '*.txt' },
    ])
      expect(emptyingOf({ ...before, ...change })).not.toBe(emptyingOf(before));
  });

  it('can be saved with a name and an account', () => {
    expect(missingIn(firstRule)).toEqual(['account']);
    expect(missingIn({ ...firstRule, account: 1 })).toEqual([]);
  });

  it('says which fields it needs', () => {
    const rule = { ...firstRule, account: 1 };
    expect(missingIn({ ...rule, order: null, maximum_age: null })).toEqual(['order', 'maximum_age']);
    for (const action of [actions.move, actions.keyword]) {
      expect(missingIn({ ...rule, action, action_parameter: ' ' })).toEqual(['action_parameter']);
      expect(missingIn({ ...rule, action, action_parameter: 'Archive' })).toEqual([]);
    }
    const fixed = { ...rule, assign_correspondent_from: correspondents.fixed };
    expect(missingIn(fixed)).toEqual(['assign_correspondent']);
    expect(missingIn({ ...fixed, assign_correspondent: 3 })).toEqual([]);
  });

  it('knows when it takes everything out of a folder', () => {
    for (const action of [actions.delete, actions.move]) {
      expect(emptiesFolder({ ...firstRule, action })).toBe(true);
      expect(emptiesFolder({ ...firstRule, action, filter_subject: ' ' })).toBe(true);
      expect(emptiesFolder({ ...firstRule, action, filter_from: 'bank' })).toBe(false);
    }
    expect(emptiesFolder(firstRule)).toBe(false);
  });

  it('sends nothing for an empty condition, and the folder with each new action', () => {
    const all = { ...firstRule, action: actions.move, action_parameter: ' Archive ' };
    expect(ruleChange({ filter_from: ' bank ', filter_to: '' }, all)).toEqual({
      filter_from: 'bank',
      filter_to: null,
    });
    // Only the action is another one. The server wants both.
    expect(ruleChange({ action: actions.move }, all)).toEqual({
      action: actions.move,
      action_parameter: 'Archive',
    });
    expect(ruleChange({ action: actions.read }, all)).toEqual({ action: actions.read });
    expect(ruleChange({ order: null, account: 4 }, all)).toEqual({ account: 4 });
  });

  it('knows what it takes', () => {
    expect([scopes.files, scopes.mail, scopes.both].map(takesFiles)).toEqual([true, false, true]);
    expect([scopes.files, scopes.mail, scopes.both].map(takesMail)).toEqual([false, true, true]);
  });

  it('finds a mail without a date, whatever the offset of that year was', () => {
    expect(hasNoDate('1900-01-01T00:00:00+00:53:28')).toBe(true);
    expect(hasNoDate('2026-01-01T00:00:00+01:00')).toBe(false);
  });
});

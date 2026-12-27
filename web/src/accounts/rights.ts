/**
 * The global rights as rows of a table. The server knows more rights than these, because it stores the ones of
 * paperless-ngx too. They are never shown, and never change here.
 */

/** In the order of the columns. */
export const actions = ['add', 'change', 'delete', 'view'] as const;
export type Action = (typeof actions)[number];

const types = [
  'document',
  'tag',
  'correspondent',
  'documenttype',
  'storagepath',
  'savedview',
  'paperlesstask',
  'applicationconfiguration',
  'uisettings',
  'logentry',
  'note',
  'mailaccount',
  'mailrule',
  'user',
  'group',
  'sharelink',
  'sharelinkbundle',
  'customfield',
  'workflow',
  'ocrtemplate',
  'processedmail',
] as const;
const onlyView = ['global_statistics', 'system_monitoring'] as const;

export type RightType = (typeof types)[number] | (typeof onlyView)[number];

export interface RightRow {
  type: RightType;
  codes: Partial<Record<Action, string>>;
}

/** Without the history on the server, nobody can see one, and the row would only raise questions. */
export function rightRows(hasHistory: boolean): RightRow[] {
  const all = types.map((type) => ({
    type,
    codes: Object.fromEntries(actions.map((action) => [action, `${action}_${type}`])),
  }));
  const single = onlyView.map((type) => ({ type, codes: { view: `view_${type}` } }));
  return [...all, ...single].filter(({ type }) => hasHistory || type !== 'logentry');
}

export const codesOf = (rows: readonly RightRow[]): string[] =>
  rows.flatMap(({ codes }) => Object.values(codes));

/** Where the rights of an account come from. A group has only its own ones. */
export interface Rights {
  /** The codes of the account itself. */
  own: readonly string[];
  /** The names of the groups that give a right. Without a name, the user may not see the group. */
  inherited: ReadonlyMap<string, readonly string[]>;
  isSuperuser: boolean;
  /** Whether the person at the screen can give this right. */
  mayGive: (code: string) => boolean;
}

export const isGranted = ({ own, inherited, isSuperuser }: Rights, code: string): boolean =>
  isSuperuser || inherited.has(code) || own.includes(code);

/** A right that comes from somewhere else stays, and a right that the person lacks can only go away. */
export const isLocked = (rights: Rights, code: string): boolean =>
  rights.isSuperuser || rights.inherited.has(code) || !(rights.own.includes(code) || rights.mayGive(code));

export type BoxState = 'all' | 'some' | 'none';

export function stateOf(rights: Rights, codes: readonly string[]): BoxState {
  const granted = codes.filter((code) => isGranted(rights, code)).length;
  if (granted === codes.length) return 'all';
  return granted ? 'some' : 'none';
}

/**
 * The own rights after a press on a box for several codes. It gives all rights that it can. If the account has
 * all of these already, it takes them away.
 */
export function pressed(rights: Rights, codes: readonly string[]): string[] {
  const open = codes.filter((code) => !isLocked(rights, code));
  const isComplete = open.every((code) => rights.own.includes(code));
  const others = rights.own.filter((code) => !open.includes(code));
  return isComplete ? others : [...others, ...open];
}

interface GroupRights {
  name: string;
  permissions: readonly string[];
}

/**
 * The rights from the groups that the form has now. Somebody who may not see the groups cannot change them
 * either. Then the stored rights count, which have the name of a part in front, for example `documents.view_tag`.
 */
export function inheritedFrom(
  groups: ReadonlyMap<number, GroupRights> | null | undefined,
  chosen: readonly number[],
  stored: readonly string[],
): Map<string, string[]> {
  const inherited = new Map<string, string[]>();
  if (!groups) {
    for (const code of stored) inherited.set(code.slice(code.indexOf('.') + 1), []);
    return inherited;
  }
  for (const id of chosen) {
    const { name = '', permissions = [] } = groups.get(id) ?? {};
    for (const code of permissions) inherited.set(code, [...(inherited.get(code) ?? []), name]);
  }
  return inherited;
}

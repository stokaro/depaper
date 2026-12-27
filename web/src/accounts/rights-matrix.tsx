import { useId } from 'react';
import { Cell, Column, Row, Table, TableBody, TableHeader } from 'react-aria-components';
import { AlarmIcon } from '../parts/icons.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { RightCheck } from './right-check.tsx';
import {
  type Action,
  actions,
  codesOf,
  isGranted,
  isLocked,
  pressed,
  type RightRow,
  type RightSection,
  type Rights,
  type RightType,
  rowsOf,
  type SectionRows,
  stateOf,
} from './rights.ts';
import styles from './rights-matrix.module.css';

const sectionNames = {
  documents: 'rights-documents',
  sharing: 'rights-sharing',
  automation: 'rights-automation',
  people: 'rights-people',
  server: 'rights-server',
} as const satisfies Record<RightSection, PlainMessageId>;

const names = {
  document: 'title-documents',
  tag: 'title-tags',
  correspondent: 'title-correspondents',
  documenttype: 'title-document-types',
  storagepath: 'title-storage-paths',
  savedview: 'title-saved-views',
  paperlesstask: 'title-tasks',
  applicationconfiguration: 'title-configuration',
  uisettings: 'right-interface',
  logentry: 'right-history',
  note: 'right-notes',
  mailaccount: 'right-mail-accounts',
  mailrule: 'right-mail-rules',
  user: 'right-users',
  group: 'right-groups',
  sharelink: 'title-share-links',
  sharelinkbundle: 'right-share-bundles',
  customfield: 'title-custom-fields',
  workflow: 'title-workflows',
  ocrtemplate: 'title-ocr-templates',
  processedmail: 'right-processed-mail',
  global_statistics: 'right-statistics',
  system_monitoring: 'right-monitoring',
} as const satisfies Record<RightType, PlainMessageId>;

const notes: Partial<Record<RightType, PlainMessageId>> = {
  paperlesstask: 'right-tasks-note',
  uisettings: 'right-interface-note',
  logentry: 'right-history-note',
  processedmail: 'right-processed-mail-note',
  global_statistics: 'right-statistics-note',
  system_monitoring: 'right-monitoring-note',
};
/** Whoever has one of these can reach more than its name says. */
const warnings: Partial<Record<RightType, PlainMessageId>> = {
  applicationconfiguration: 'right-configuration-warning',
  workflow: 'right-workflows-warning',
};

const actionNames = {
  add: 'right-add',
  change: 'right-change',
  delete: 'right-delete',
  view: 'right-view',
} as const satisfies Record<Action, PlainMessageId>;

/**
 * All rights with a box for each. The arrow keys go from box to box, and the table is one stop for Tab. On a phone,
 * each type has its boxes below its name.
 */
export function RightsMatrix({
  sections,
  rights,
  onChange,
}: {
  sections: readonly SectionRows[];
  rights: Rights;
  onChange: (own: string[]) => void;
}) {
  const { text } = useLanguage();
  const id = useId();
  const box = (name: string, codes: readonly string[], action: string, note?: string) => (
    <RightCheck
      label={text('right-box', { type: name, action })}
      word={action}
      value={stateOf(rights, codes)}
      isReadOnly={codes.every((code) => isLocked(rights, code))}
      onChange={() => onChange(pressed(rights, codes))}
      describedBy={note}
    />
  );
  /** A row for many types, with one box. */
  const wide = (key: string, name: string, rows: readonly RightRow[], look: string | undefined) => (
    <Row key={key} id={key} className={look ?? ''} textValue={name}>
      <Cell className={styles.type ?? ''}>{name}</Cell>
      <Cell>{box(name, codesOf(rows), text('right-all'))}</Cell>
      {actions.map((action) => (
        <Cell key={action} className={styles.none ?? ''} />
      ))}
    </Row>
  );
  return (
    <Table aria-label={text('rights')} className={styles.table ?? ''}>
      <TableHeader className={styles.head ?? ''}>
        <Column isRowHeader className={styles.type ?? ''}>
          <span className={styles.title}>{text('right-type')}</span>
        </Column>
        <Column>
          <span className={styles.title}>{text('right-all')}</span>
        </Column>
        {actions.map((action) => (
          <Column key={action}>
            <span className={styles.title}>{text(actionNames[action])}</span>
          </Column>
        ))}
      </TableHeader>
      <TableBody>
        {wide('everything', text('rights-everything'), rowsOf(sections), styles.everything)}
        {sections.flatMap(({ section, rows }) => [
          wide(section, text(sectionNames[section]), rows, styles.section),
          ...rows.map(({ type, codes }) => {
            const name = text(names[type]);
            const all = Object.values(codes);
            const sources = [...new Set(all.flatMap((code) => rights.inherited.get(code) ?? []))];
            const isInherited = !rights.isSuperuser && all.some((code) => rights.inherited.has(code));
            const note = isInherited ? `${id}-${type}` : undefined;
            const { [type]: explanation } = notes;
            const { [type]: warning } = warnings;
            return (
              <Row key={type} id={type} textValue={name}>
                <Cell className={styles.type ?? ''}>
                  <span className={styles.name}>{name}</span>
                  {explanation && <span className={styles.note}>{text(explanation)}</span>}
                  {warning && (
                    <span className={styles.warning}>
                      <AlarmIcon />
                      <span>{text(warning)}</span>
                    </span>
                  )}
                  {isInherited && (
                    <span id={note} className={styles.source}>
                      {sources.length
                        ? text('right-from-groups', { count: sources.length, names: sources.join(', ') })
                        : text('right-from-unseen-groups')}
                    </span>
                  )}
                </Cell>
                <Cell className={all.length > 1 ? '' : (styles.none ?? '')}>
                  {all.length > 1 && box(name, all, text('right-all'), note)}
                </Cell>
                {actions.map((action) => {
                  const { [action]: code } = codes;
                  const isFromGroup = !!code && rights.inherited.has(code);
                  return (
                    <Cell key={action} className={code ? '' : (styles.none ?? '')}>
                      {code && box(name, [code], text(actionNames[action]), isFromGroup ? note : undefined)}
                    </Cell>
                  );
                })}
              </Row>
            );
          }),
        ])}
      </TableBody>
    </Table>
  );
}

/** How many rights of the account the table does not show. They stay as they are. */
export const unseenRights = (sections: readonly SectionRows[], rights: Rights): number => {
  const known = new Set(codesOf(rowsOf(sections)));
  return rights.own.filter((code) => !known.has(code) && isGranted(rights, code)).length;
};

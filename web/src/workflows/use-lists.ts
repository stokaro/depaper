import { useQuery } from '@tanstack/react-query';
import type { CustomField, Name, Person, Tag } from '../api/client.ts';
import { useNames } from '../documents/names.ts';
import { useCustomFields } from '../documents/use-custom-fields.ts';
import { mailRulesQuery } from '../mail/requests.ts';
import { may } from '../pages/table.ts';
import { usePeople } from '../parts/people.ts';
import { useMyself } from '../start/app.tsx';
import { unnoticed as meta } from '../start/failing.ts';

/** Null means that the user may not see this list, and undefined that it has not come. */
type Known<Item> = ReadonlyMap<number, Item> | null | undefined;

export interface Lists {
  tags: Known<Tag>;
  correspondents: Known<Name>;
  types: Known<Name>;
  paths: Known<Name>;
  fields: Known<CustomField>;
  rules: Known<Name>;
  users: Known<Person>;
  groups: Known<Name>;
}

export type ListName = keyof Lists;

/**
 * Everything that a filter or an action can name. A list that does not load leaves the rest usable. The dialog says
 * itself what is missing, so no notice comes for each list.
 */
export function useLists(): { lists: Lists; missing: ListName[]; loadAgain: () => void } {
  const myself = useMyself();
  const { names, failed } = useNames(undefined, 0, meta);
  const { fields, failed: failedFields } = useCustomFields(true, undefined, 0, meta);
  const seesRules = may(myself, 'view_mailrule');
  const rules = useQuery({ ...mailRulesQuery, meta, enabled: seesRules });
  const people = usePeople();
  const lists: Lists = {
    tags: names.tag,
    correspondents: names.correspondent,
    types: names.document_type,
    paths: names.storage_path,
    fields,
    rules: seesRules ? rules.data && new Map(rules.data.map((rule) => [rule.id, rule])) : null,
    users: people.users,
    groups: people.groups,
  };
  const hasFailed = failed.length > 0 || failedFields.length > 0 || rules.isError || !!people.failed;
  return {
    lists,
    missing: hasFailed ? (Object.keys(lists) as ListName[]).filter((name) => lists[name] === undefined) : [],
    loadAgain: () => {
      for (const query of [...failed, ...failedFields, ...(rules.isError ? [rules] : [])])
        void query.refetch();
      people.failed?.again();
    },
  };
}

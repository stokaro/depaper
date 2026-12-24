import { useQuery } from '@tanstack/react-query';
import { useEffect } from 'react';
import type { CustomField, Document } from '../api/client.ts';
import { customFieldsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';

/** Null means that the user may not see custom fields, and undefined that they are still on their way. */
export type CustomFields = ReadonlyMap<number, CustomField> | null | undefined;

/**
 * The names and types of all custom fields. A document can have a field that is newer than the list, so this
 * asks once more before a field counts as unknown.
 */
export function useCustomFields(
  isNeeded: boolean,
  documents: readonly Pick<Document, 'custom_fields'>[] | undefined,
  loadedAt = 0,
) {
  const isAllowed = may(useMyself(), 'view_customfield');
  const fields = useQuery({ ...customFieldsQuery, enabled: isAllowed && isNeeded });
  const { data, dataUpdatedAt, isFetching, refetch } = fields;
  const isOld = !!data && !isFetching && dataUpdatedAt < loadedAt;
  const hasNew =
    isOld && !!documents?.some(({ custom_fields }) => custom_fields.some(({ field }) => !data.has(field)));
  useEffect(() => {
    if (hasNew) refetch();
  }, [hasNew, refetch]);
  return { fields: (isAllowed ? data : null) as CustomFields, failed: fields.isError ? [fields] : [] };
}

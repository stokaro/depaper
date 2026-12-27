import { type QueryMeta, useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import type { CustomField, Document } from '../api/client.ts';
import { customFieldsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';

/** Null means that the user may not see custom fields, and undefined that they are still on their way. */
export type CustomFields = ReadonlyMap<number, CustomField> | null | undefined;

/** The fields that this page has known since it is open, also when somebody has deleted them meanwhile. */
export type SeenFields = ReadonlyMap<number, CustomField>;

/**
 * The names and types of all custom fields. A document can have a field that is newer than the list, so this
 * asks once more before a field counts as unknown.
 */
export function useCustomFields(
  isNeeded: boolean,
  documents: readonly Pick<Document, 'custom_fields'>[] | undefined,
  loadedAt = 0,
  meta?: QueryMeta,
) {
  const isAllowed = may(useMyself(), 'view_customfield');
  const fields = useQuery({ ...customFieldsQuery, ...(meta && { meta }), enabled: isAllowed && isNeeded });
  const { data, dataUpdatedAt, errorUpdatedAt, isFetching, refetch } = fields;
  // A failure counts too, so this asks once for each load of the documents.
  const isOld = !!data && !isFetching && Math.max(dataUpdatedAt, errorUpdatedAt) < loadedAt;
  const hasNew =
    isOld && !!documents?.some(({ custom_fields }) => custom_fields.some(({ field }) => !data.has(field)));
  useEffect(() => {
    if (hasNew) refetch();
  }, [hasNew, refetch]);
  const [last, setLast] = useState(data);
  const [seen, setSeen] = useState<SeenFields>(() => new Map(data));
  if (data !== last) {
    setLast(data);
    setSeen(new Map([...seen, ...(data ?? [])]));
  }
  return {
    fields: (isAllowed ? data : null) as CustomFields,
    seen,
    failed: fields.isError ? [fields] : [],
    isLoading: fields.isLoading,
  };
}

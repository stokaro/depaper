import { type QueryMeta, type UseQueryResult, useQuery } from '@tanstack/react-query';
import { useEffect, useMemo } from 'react';
import type { Document, Name, Tag } from '../api/client.ts';
import {
  correspondentsQuery,
  documentTypesQuery,
  ownersQuery,
  storagePathsQuery,
  tagsQuery,
} from '../api/queries.ts';
import { nameOfUser } from '../api/user-names.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';

/** Null means that the user may not see this kind at all, and undefined that the names are still on their way. */
type Known<Item> = ReadonlyMap<number, Item> | null | undefined;

/** The names of everything that a document points to. An ID without a name is private or gone. */
export interface Names {
  correspondent: Known<Name>;
  document_type: Known<Name>;
  storage_path: Known<Name>;
  tag: Known<Tag>;
  /** Without the right to see users, only the user itself is here. */
  owner: ReadonlyMap<number, Name> | undefined;
}

/**
 * Loads the names. An ID without a name can belong to something that is newer
 * than the names. So for the shown documents, this asks for the names once
 * more before the page calls an ID private. A page that says itself what is missing gives `unnoticed` as `meta`.
 */
export function useNames(
  documents?: Document[],
  loadedAt = 0,
  meta?: QueryMeta,
): {
  names: Names;
  failed: UseQueryResult[];
  /** Some names are on their way for the first time. */
  isLoading: boolean;
} {
  const myself = useMyself();
  const [seesCorrespondents, seesTypes, seesPaths, seesTags, seesOwners] = [
    may(myself, 'view_correspondent'),
    may(myself, 'view_documenttype'),
    may(myself, 'view_storagepath'),
    may(myself, 'view_tag'),
    may(myself, 'view_user'),
  ];
  const more = meta && { meta };
  const correspondents = useQuery({ ...correspondentsQuery, ...more, enabled: seesCorrespondents });
  const documentTypes = useQuery({ ...documentTypesQuery, ...more, enabled: seesTypes });
  const storagePaths = useQuery({ ...storagePathsQuery, ...more, enabled: seesPaths });
  const tags = useQuery({ ...tagsQuery, ...more, enabled: seesTags });
  const owners = useQuery({ ...ownersQuery, ...more, enabled: seesOwners });

  useEffect(() => {
    const refresh = (
      query: UseQueryResult<ReadonlyMap<number, unknown>>,
      idsOf: (document: Document) => (number | null)[],
    ) => {
      const { data, dataUpdatedAt, errorUpdatedAt, isFetching } = query;
      // A failure counts too: this asks once for each load of the documents, and not again and again.
      if (!data || isFetching || Math.max(dataUpdatedAt, errorUpdatedAt) >= loadedAt) return;
      const isMissing = (id: number | null) => id !== null && !data.has(id);
      if (documents?.some((document) => idsOf(document).some(isMissing))) query.refetch();
    };
    refresh(correspondents, ({ correspondent }) => [correspondent]);
    refresh(documentTypes, ({ document_type }) => [document_type]);
    refresh(storagePaths, ({ storage_path }) => [storage_path]);
    refresh(tags, (document) => document.tags);
    refresh(owners, ({ owner }) => [owner]);
  }, [documents, loadedAt, correspondents, documentTypes, storagePaths, tags, owners]);

  const { user } = myself;
  const names = useMemo(
    (): Names => ({
      correspondent: seesCorrespondents ? correspondents.data : null,
      document_type: seesTypes ? documentTypes.data : null,
      storage_path: seesPaths ? storagePaths.data : null,
      tag: seesTags ? tags.data : null,
      owner: seesOwners ? owners.data : new Map([[user.id, { id: user.id, name: nameOfUser(user) }]]),
    }),
    [
      seesCorrespondents,
      correspondents.data,
      seesTypes,
      documentTypes.data,
      seesPaths,
      storagePaths.data,
      seesTags,
      tags.data,
      seesOwners,
      owners.data,
      user,
    ],
  );
  const all = [correspondents, documentTypes, storagePaths, tags, owners];
  return {
    names,
    failed: all.filter((query) => query.isError),
    isLoading: all.some((query) => query.isLoading),
  };
}

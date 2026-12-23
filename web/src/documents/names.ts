import { type UseQueryResult, useQuery } from '@tanstack/react-query';
import { useEffect, useMemo } from 'react';
import type { Document, Name, Tag } from '../api/client.ts';
import {
  correspondentsQuery,
  documentTypesQuery,
  nameOfUser,
  ownersQuery,
  storagePathsQuery,
  tagsQuery,
} from '../api/queries.ts';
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
 * more before the page calls an ID private.
 */
export function useNames(documents?: Document[], loadedAt = 0): { names: Names; failed: UseQueryResult[] } {
  const myself = useMyself();
  const [seesCorrespondents, seesTypes, seesPaths, seesTags, seesOwners] = [
    may(myself, 'view_correspondent'),
    may(myself, 'view_documenttype'),
    may(myself, 'view_storagepath'),
    may(myself, 'view_tag'),
    may(myself, 'view_user'),
  ];
  const correspondents = useQuery({ ...correspondentsQuery, enabled: seesCorrespondents });
  const documentTypes = useQuery({ ...documentTypesQuery, enabled: seesTypes });
  const storagePaths = useQuery({ ...storagePathsQuery, enabled: seesPaths });
  const tags = useQuery({ ...tagsQuery, enabled: seesTags });
  const owners = useQuery({ ...ownersQuery, enabled: seesOwners });

  useEffect(() => {
    const refresh = (
      query: UseQueryResult<ReadonlyMap<number, unknown>>,
      idsOf: (document: Document) => (number | null)[],
    ) => {
      const { data, dataUpdatedAt, isFetching } = query;
      if (!data || isFetching || dataUpdatedAt >= loadedAt) return;
      const isMissing = (id: number | null) => id !== null && !data.has(id);
      if (documents?.some((document) => idsOf(document).some(isMissing))) query.refetch();
    };
    refresh(correspondents, ({ correspondent }) => [correspondent]);
    refresh(documentTypes, ({ document_type }) => [document_type]);
    refresh(storagePaths, ({ storage_path }) => [storage_path]);
    refresh(tags, (document) => document.tags);
  }, [documents, loadedAt, correspondents, documentTypes, storagePaths, tags]);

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
  return {
    names,
    failed: [correspondents, documentTypes, storagePaths, tags, owners].filter((query) => query.isError),
  };
}

/** A tag with everything above it, the highest first. Damaged data could have a circle. */
export function tagPath(tag: Tag, tags: ReadonlyMap<number, Tag>): Tag[] {
  const path = [tag];
  for (let above = tag.parent; above !== null; above = path[0]?.parent ?? null) {
    const next = tags.get(above);
    if (!next || path.includes(next)) break;
    path.unshift(next);
  }
  return path;
}

/** All tags below this one, on every level. */
export function tagsBelow(id: number, tags: ReadonlyMap<number, Tag>): number[] {
  const children = new Map<number, number[]>();
  for (const { id: child, parent } of tags.values()) {
    if (parent !== null) children.set(parent, [...(children.get(parent) ?? []), child]);
  }
  const below: number[] = [];
  const open = [id];
  for (let next = open.pop(); next !== undefined; next = open.pop()) {
    for (const child of children.get(next) ?? []) {
      if (child === id || below.includes(child)) continue;
      below.push(child);
      open.push(child);
    }
  }
  return below;
}

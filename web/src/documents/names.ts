import { useQuery } from '@tanstack/react-query';
import { correspondentsQuery, documentTypesQuery, tagsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';

/**
 * The names behind the numbers in a document. Without the right to view a type,
 * nobody asks for its names, and `isEnabled` is false. The page then has no
 * field for it, because the server would refuse the whole list.
 */
export function useNames() {
  const myself = useMyself();
  return {
    correspondents: useQuery({ ...correspondentsQuery, enabled: may(myself, 'view_correspondent') }),
    documentTypes: useQuery({ ...documentTypesQuery, enabled: may(myself, 'view_documenttype') }),
    tags: useQuery({ ...tagsQuery, enabled: may(myself, 'view_tag') }),
  };
}

import { useQuery } from '@tanstack/react-query';
import { allPages } from '../../api/all-pages.ts';
import { api, body } from '../../api/client.ts';
import { may } from '../../pages/table.ts';
import { useMyself } from '../../start/app.tsx';
import { triggers } from '../../workflows/triggers.ts';

/** The action is absent on older servers and for users without the rights to run it. */
export function useManualWorkflows() {
  const myself = useMyself();
  const parts = myself.settings.workflow_parts as { triggers?: unknown } | undefined;
  const enabled =
    may(myself, 'view_workflow') &&
    may(myself, 'change_document') &&
    Array.isArray(parts?.triggers) &&
    parts.triggers.includes(triggers.manual);
  const { data } = useQuery({
    enabled,
    queryKey: ['workflows', 'manual'],
    queryFn: () =>
      allPages(async (page) => {
        const query = { ...page, trigger_type: triggers.manual, enabled: true };
        return body(await api.GET('/api/workflows/', { params: { query } }));
      }),
  });
  return enabled
    ? (data?.filter((rule) => rule.enabled && rule.triggers.some(({ type }) => type === triggers.manual)) ??
        [])
    : [];
}

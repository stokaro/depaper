import { useQuery } from '@tanstack/react-query';
import { may } from '../pages/table.ts';
import { Message } from '../parts/message.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { workflowsQuery } from './requests.ts';
import { type FilterKind, workflowsWith } from './workflow.ts';

/**
 * For the question before something is deleted. Without its filter, a workflow would act on more documents, so the
 * server turns it off. Somebody without the right to see workflows learns neither a name nor a number.
 */
export function TurnedOff({ kind, ids }: { kind: FilterKind; ids: readonly number[] }) {
  const { text } = useLanguage();
  const isAllowed = may(useMyself(), 'view_workflow');
  const { data } = useQuery({ ...workflowsQuery, enabled: isAllowed, staleTime: 0 });
  // Until the list is there, the general sentence is right too.
  if (!isAllowed || !data) return <p>{text('workflows-can-turn-off')}</p>;
  const names = workflowsWith(data, kind, ids).map(({ name }) => name);
  if (!names.length) return null;
  return (
    <Message kind="alarm">
      {text('workflows-turn-off', { count: names.length, names: names.join(', ') })}
    </Message>
  );
}

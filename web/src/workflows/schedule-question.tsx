import { useEffect, useState } from 'react';
import { api, body } from '../api/client.ts';
import { Loading } from '../parts/loading.tsx';
import { Message } from '../parts/message.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { useLanguage } from '../text/language.tsx';
import { sentOf, trashesAll, triggers, type Workflow, type WorkflowFields } from './workflow.ts';

type Proposed = WorkflowFields['triggers'];

export const hasSchedule = (fields: WorkflowFields) =>
  fields.triggers.entries.some((one) => one.type === triggers.scheduled);

async function countDue(stored: Workflow | undefined, proposed: Proposed, signal: AbortSignal) {
  const entries = proposed.entries.filter((one) => one.type === triggers.scheduled);
  const sent = sentOf({ triggers: { entries } }, stored).triggers ?? [];
  return body(
    await api.POST('/api/workflows/schedule_preview/', {
      body: {
        ...(stored && { workflow: stored.id }),
        triggers: sent.map((one) => ({ ...one, type: triggers.scheduled })),
      },
      signal,
    }),
  );
}

interface Count {
  proposed: Proposed;
  stored: Workflow | undefined;
  result: Awaited<ReturnType<typeof countDue>> | null;
  error?: Error;
}

/** Never show the previous count for a new set of filters. */
export function useScheduleCount(stored: Workflow | undefined, proposed: Proposed | undefined, delay = 0) {
  const [answer, setAnswer] = useState<Count>();
  useEffect(() => {
    if (!proposed) return;
    const controller = new AbortController();
    const { signal } = controller;
    const timer = setTimeout(() => {
      void countDue(stored, proposed, signal).then(
        (result) => {
          if (!signal.aborted) setAnswer({ result, proposed, stored });
        },
        (error: Error) => {
          if (!signal.aborted) setAnswer({ result: null, error, proposed, stored });
        },
      );
    }, delay);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [proposed, stored, delay]);
  return answer && answer.proposed === proposed && answer.stored === stored ? answer : undefined;
}

export function Due({ count }: { count: Count | undefined }) {
  const { text } = useLanguage();
  if (!count) return <Loading />;
  if (count.result?.due == null) return <>{text('workflow-due-unknown')}</>;
  return (
    <>
      {text('workflow-due', { count: count.result.due })}
      {!count.result.all_documents && <> {text('workflow-due-visible')}</>}
    </>
  );
}

interface Props {
  stored: Workflow;
  fields: WorkflowFields;
  onClose: () => void;
  onConfirm: () => void;
}

export function ScheduleQuestion({ stored, fields, onClose, onConfirm }: Props) {
  const { text } = useLanguage();
  const count = useScheduleCount(stored, fields.triggers);
  const blocked = count?.result?.due == null;
  return (
    <RemovalQuestion
      title={text('workflow-turn-on-ask')}
      confirm={text('mail-turn-on-confirm')}
      isOpen
      isBusy={blocked}
      error={count?.error ?? null}
      onClose={onClose}
      onConfirm={() => {
        if (!blocked) onConfirm();
      }}
    >
      <p>{text('workflow-turn-on-name', { name: fields.name })}</p>
      {stored.schedule_needs_review && <Message kind="alarm">{text('workflow-restored-schedule')}</Message>}
      <Message kind={count && blocked ? 'alarm' : 'info'}>
        <Due count={count} />
      </Message>
      {trashesAll({ triggers: fields.triggers.entries, actions: fields.actions.entries }) && (
        <Message kind="alarm">{text('workflow-trashes-all')}</Message>
      )}
    </RemovalQuestion>
  );
}

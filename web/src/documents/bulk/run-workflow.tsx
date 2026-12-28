import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import { CheckField } from '../../parts/check-field.tsx';
import { ChoiceField, type Typed } from '../../parts/choice-fields.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { isRunning } from '../../workflows/parts.ts';
import { loadWorkflowsAgain, readWorkflow } from '../../workflows/requests.ts';
import { actions, type Workflow } from '../../workflows/workflow.ts';
import type { ReadOneProps } from './read-one.tsx';
import { newsFor, useSending } from './use-sending.ts';

type Question = Omit<Parameters<typeof RemovalQuestion>[0], 'title' | 'confirm' | 'children' | 'onConfirm'>;
interface Props extends Question {
  choices: Workflow[];
  count: number;
  single?: boolean;
  onRun: (workflow: number, usesFilters: boolean) => void;
}

/** Keep the choice the user saw until the dialog closes. Never send a different rule after a refresh. */
export function RunWorkflow({ choices, count, single = false, onRun, ...question }: Props) {
  const { text } = useLanguage();
  const { settings } = useMyself();
  const queries = useQueryClient();
  const [rules] = useState(choices);
  const [id, setId] = useState<number | null>(rules[0]?.id ?? null);
  const [typed, setTyped] = useState<Typed>();
  const [ignore, setIgnore] = useState(single);
  const [checking, setChecking] = useState(false);
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState<unknown>();
  const current = typed ? undefined : rules.find((one) => one.id === id);
  const trash = current?.actions.some(({ type }) => type === actions.trash);
  const waits = current?.actions.some(({ type }) => !isRunning(settings, 'actions', type));
  const busy = checking || question.isBusy;
  const closed = useRef(false);
  useLayoutEffect(() => {
    closed.current = false;
    return () => {
      closed.current = true;
    };
  }, []);

  const run = async () => {
    if (!current || busy || changed) return;
    setChecking(true);
    setError(undefined);
    try {
      const latest = await readWorkflow(current.id);
      if (closed.current) return;
      if (JSON.stringify(latest) !== JSON.stringify(current)) {
        setChanged(true);
        void loadWorkflowsAgain(queries);
        return;
      }
      onRun(current.id, !ignore);
    } catch (reason) {
      if (!closed.current) setError(reason);
    } finally {
      if (!closed.current) setChecking(false);
    }
  };

  return (
    <RemovalQuestion
      {...question}
      title={text('run-question', { count })}
      confirm={text('run-confirm')}
      isBusy={busy || changed || !current}
      onConfirm={() => void run()}
    >
      <ChoiceField<number, Workflow>
        label={text('run-choice')}
        value={id}
        onChange={setId}
        typed={typed}
        onTyped={setTyped}
        isReadOnly={busy || changed}
        items={rules}
      />
      <CheckField
        label={text('run-ignore')}
        hint={text('run-ignore-help')}
        value={ignore}
        isReadOnly={busy || changed}
        onChange={setIgnore}
      />
      <p>{text('run-latest')}</p>
      {waits && <Message kind="info">{text('workflow-action-waits')}</Message>}
      {trash && !waits && <Message kind="alarm">{text(ignore ? 'run-trash-all' : 'run-trash')}</Message>}
      {(changed || !rules.length) && <Message kind="alarm">{text('run-changed')}</Message>}
      {error != null && <Failure error={error} />}
    </RemovalQuestion>
  );
}

export interface RunOneProps extends ReadOneProps {
  choices: Workflow[];
}

export function RunOne({ document: { id, title }, choices, onClose, isOpen }: RunOneProps) {
  const { text } = useLanguage();
  const close = () => {
    sending.end();
    onClose();
  };
  const sending = useSending(close);
  const begin = useEffectEvent(() =>
    sending.begin({ chosen: { isAll: false, ids: new Set([id]) }, filters: {}, count: 1 }),
  );
  useEffect(() => {
    if (isOpen) begin();
  }, [isOpen]);
  const { target } = sending;
  return (
    <RunWorkflow
      choices={choices}
      single
      count={1}
      isOpen={isOpen}
      isBusy={sending.isBusy || !target?.count}
      error={sending.error}
      change={newsFor(sending, new Map([[id, title]]), text)}
      onRun={(workflow, usesFilters) =>
        target && sending.send({ kind: 'workflow', workflow, usesFilters }, target)
      }
      onClose={close}
    />
  );
}

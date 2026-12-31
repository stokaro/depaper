import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { detailsOf } from '../attributes/kinds.ts';
import mailStyles from '../mail/mail.module.css';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { LooseCheck } from '../parts/check-field.tsx';
import { type Deed, Deeds } from '../parts/deeds.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { AlarmIcon, CopyIcon, EditIcon, PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, Message, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowButton } from '../parts/row-link.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { Table } from '../parts/table.tsx';
import { useSwitch } from '../parts/use-switch.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { isRunning, runningOf, suggestionNotice, trashNotice } from './parts.ts';
import {
  changeWorkflow,
  deleteWorkflow,
  loadWorkflowsAgain,
  readWorkflow,
  workflowsQuery,
} from './requests.ts';
import { hasSchedule, ScheduleQuestion } from './schedule-question.tsx';
import { actionNames, triggerNames } from './words.ts';
import {
  type ActionType,
  actions,
  copyOf,
  type TriggerType,
  trashesAll,
  type Workflow,
  type WorkflowFields,
  workflowFieldsOf,
} from './workflow.ts';
import styles from './workflows.module.css';

const loadDialog = async () => (await import('./workflow-dialog.tsx')).WorkflowDialog;

const changeState = async (id: number, enabled: boolean) => {
  const answer = await changeWorkflow(id, { enabled });
  return { enabled: 'enabled' in answer ? answer.enabled : enabled };
};

/** What happens to documents by itself. */
export function WorkflowsPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const list = useQuery(workflowsQuery);
  const [mayAdd, mayChange, mayDelete] = [
    may(myself, 'add_workflow'),
    may(myself, 'change_workflow'),
    may(myself, 'delete_workflow'),
  ];
  const [editing, setEditing] = useState<{ id?: number; first?: WorkflowFields }>();
  const [isEditing, setIsEditing] = useState(false);
  const [asked, setAsked] = useState<Workflow>();
  const [isAsking, setAsking] = useState(false);
  const turning = useSwitch({
    change: changeState,
    loadAgain: loadWorkflowsAgain,
    updatedAt: list.dataUpdatedAt,
  });
  /** A workflow that sends everything to the trash. Its question has the words of the editor. */
  const [daring, setDaring] = useState<Workflow>();
  const [isDaring, setIsDaring] = useState(false);
  const [schedule, setSchedule] = useState<{ workflow: Workflow; fields: WorkflowFields }>();
  const check = useMutation({ mutationFn: readWorkflow, gcTime: 0 });
  const failureText = useFailureText();
  const turn = (workflow: Workflow, isOn: boolean, confirmed = false) => {
    if (!isOn) return turning.turn(workflow, false);
    check.mutate(workflow.id, {
      onSuccess: (latest) => {
        const fields = workflowFieldsOf(latest);
        if (
          JSON.stringify(fields) !== JSON.stringify(workflowFieldsOf(workflow)) ||
          latest.schedule_needs_review !== workflow.schedule_needs_review
        ) {
          notify({ kind: 'alarm', text: text('workflow-changed') });
          void list.refetch();
          return;
        }
        if (!confirmed && hasSchedule(fields)) {
          setSchedule({ workflow: latest, fields });
          return;
        }
        if (
          !confirmed &&
          trashesAll({ triggers: fields.triggers.entries, actions: fields.actions.entries })
        ) {
          setDaring(latest);
          setIsDaring(true);
          return;
        }
        turning.turn(latest, true);
      },
      onError: (error) => {
        notify({ kind: 'alarm', text: failureText(error) });
        void list.refetch();
      },
    });
  };
  // After a deletion, the neighbor of the button has the focus.
  const { ref, ...stays } = useFocusStays();
  const edit = (next: { id?: number; first?: WorkflowFields }) => {
    ignoreSecondClick();
    setEditing(next);
    setIsEditing(true);
  };
  const { data } = list;

  const allowed = (workflow: Workflow) =>
    myself.user.is_superuser ||
    !workflow.actions.some(({ type }) => type === actions.mail || type === actions.webhook);
  const deedsOf = (workflow: Workflow): Deed[] => {
    if (!allowed(workflow)) return [];
    const { id, name } = workflow;
    return [
      mayChange && {
        id: 'edit',
        text: text('edit'),
        label: text('label-edit', { name }),
        icon: <EditIcon />,
        run: () => edit({ id }),
      },
      mayAdd && {
        id: 'copy',
        text: text('mail-copy'),
        label: text('mail-copy-of', { name }),
        icon: <CopyIcon />,
        run: () => edit({ first: copyOf(workflow, text('mail-copy-name', { name })) }),
      },
      mayDelete && {
        id: 'delete',
        text: text('delete'),
        label: text('label-delete', { name }),
        icon: <TrashIcon />,
        run: () => {
          ignoreSecondClick();
          setAsked(workflow);
          setAsking(true);
        },
      },
    ].filter((deed) => deed !== false);
  };
  const triggersOf = ({ triggers }: Workflow) =>
    triggers.length ? (
      <ul className={styles.types}>
        {[...new Set(triggers.map(({ type }) => type as TriggerType))].map((type) => (
          <li key={type}>{text(triggerNames[type])}</li>
        ))}
      </ul>
    ) : (
      text('workflow-no-trigger')
    );
  const name = (workflow: Workflow) => {
    const isOn = turning.isOn(workflow);
    return (
      <span className={`${mailStyles.name} ${isOn ? '' : mailStyles.dimmed}`}>
        {mayChange && allowed(workflow) ? (
          <RowButton className={mailStyles.open} dir="auto" onClick={() => edit({ id: workflow.id })}>
            {workflow.name}
          </RowButton>
        ) : (
          <span dir="auto">{workflow.name}</span>
        )}
        {isPhone && <span className={mailStyles.more}>{text(isOn ? 'workflow-on' : 'workflow-off')}</span>}
        {turning.isUnknown(workflow) && <span className={mailStyles.alarm}>{text('workflow-unknown')}</span>}
        <Waiting workflow={workflow} />
        {workflow.mail_needs_review && (
          <span className={mailStyles.alarm}>{text('workflow-mail-paused')}</span>
        )}
        {workflow.webhook_needs_review && (
          <span className={mailStyles.alarm}>{text('workflow-hook-paused')}</span>
        )}
        {workflow.schedule_needs_review && (
          <span className={mailStyles.alarm}>{text('workflow-restored-schedule')}</span>
        )}
      </span>
    );
  };

  return (
    <Page
      title={text('title-workflows')}
      actions={
        mayAdd && (
          <ActionButton onPress={() => edit({})}>
            <PlusIcon />
            {text('new-workflow')}
          </ActionButton>
        )
      }
    >
      <p>{text('workflows-help')}</p>
      {list.error && <Failure error={list.error} onRetry={() => void list.refetch()} />}
      {list.isPending && <Loading />}
      {data?.length === 0 && (
        <EmptyState title={text('workflows-none')}>
          <p>{text('workflows-none-help')}</p>
        </EmptyState>
      )}
      <div
        ref={(area) => {
          ref.current = area;
        }}
        {...stays}
        className={mailStyles.area}
      >
        {data && data.length > 0 && (
          <Table<Workflow>
            label={text('title-workflows')}
            items={data}
            columns={[
              { title: text('name'), cell: name },
              ...(isPhone
                ? []
                : [
                    { title: text('mail-order'), isNumber: true, cell: ({ order }: Workflow) => order },
                    {
                      title: text('workflow-state'),
                      cell: (workflow: Workflow) => (
                        <span className={styles.state}>
                          <span className={mailStyles.check}>
                            <LooseCheck
                              label={text('mail-turn-on', { name: workflow.name })}
                              value={turning.isOn(workflow)}
                              onChange={(isOn) => turn(workflow, isOn)}
                              isDisabled={!mayChange || !allowed(workflow)}
                              isReadOnly={check.isPending && !turning.isOn(workflow)}
                            />
                          </span>
                          {text(turning.isOn(workflow) ? 'workflow-on' : 'workflow-off')}
                        </span>
                      ),
                    },
                    { title: text('workflow-triggers'), cell: triggersOf },
                  ]),
              ...(mayChange || mayAdd || mayDelete
                ? [
                    {
                      title: text('labels-actions'),
                      cell: (workflow: Workflow) => <Deeds name={workflow.name} deeds={deedsOf(workflow)} />,
                    },
                  ]
                : []),
            ]}
          />
        )}
      </div>
      <LaterDialog
        load={loadDialog}
        id={editing?.id}
        first={editing?.first}
        isOpen={isEditing}
        onClose={() => setIsEditing(false)}
      />
      <RemovalQuestion
        title={text('workflow-turn-on-ask')}
        confirm={text('mail-turn-on-confirm')}
        isOpen={isDaring}
        onClose={() => setIsDaring(false)}
        onConfirm={() => {
          setIsDaring(false);
          if (daring) turn(daring, true, true);
        }}
      >
        <p>{text('workflow-turn-on-name', { name: daring?.name ?? '' })}</p>
        <Message kind="alarm">{text('workflow-trashes-all')}</Message>
      </RemovalQuestion>
      {schedule && (
        <ScheduleQuestion
          stored={schedule.workflow}
          fields={schedule.fields}
          onClose={() => setSchedule(undefined)}
          onConfirm={() => {
            setSchedule(undefined);
            turn(schedule.workflow, true, true);
          }}
        />
      )}
      <Deletion workflow={asked} isOpen={isAsking} onClose={() => setAsking(false)} />
    </Page>
  );
}

/** A sign for a workflow with a part that Depaper does not run yet. */
function Waiting({ workflow }: { workflow: Workflow }) {
  const { text } = useLanguage();
  const { settings } = useMyself();
  const running = runningOf(settings, workflow);
  const trash = trashNotice(settings, workflow);
  const suggestions = suggestionNotice(settings, workflow);
  if (running === 'all' && !trash) return null;
  const names = [
    ...workflow.triggers
      .filter(({ type }) => !isRunning(settings, 'triggers', type))
      .map(({ type }) => text(triggerNames[type as TriggerType])),
    ...workflow.actions
      .filter(({ type }) => !isRunning(settings, 'actions', type, workflow.triggers))
      .map(({ type }) => text(actionNames[type as ActionType])),
  ];
  return (
    <span className={styles.warning}>
      <AlarmIcon />
      <span>
        {running !== 'all' && text(running === 'some' ? 'workflow-runs-partly' : 'workflow-runs-not')}{' '}
        {names.length > 0 && text('workflow-parts-missing', { names: [...new Set(names)].join(', ') })}
        {suggestions && ` ${text(suggestions)}`}
        {trash && ` ${text(trash)}`}
      </span>
    </span>
  );
}

function Deletion({
  workflow,
  isOpen,
  onClose,
}: {
  workflow: Workflow | undefined;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const { id = 0, name = '' } = workflow ?? {};
  const deletion = useMutation({
    mutationFn: ({ id }: { id: number; name: string }) => deleteWorkflow(id),
    onSuccess: (_, { name }) =>
      notify({ kind: 'good', text: language.current().text('label-deleted', { name }) }, { isKept: true }),
    onError: (error) => {
      const { text } = language.current();
      const isUnknown = !(error instanceof RequestError) || isAway(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'labels-delete-open' : 'labels-delete-failed'),
        ...(!isUnknown && { details: detailsOf(error) || failureText(error) }),
      });
    },
    onSettled: () => loadWorkflowsAgain(queries),
  });
  return (
    <RemovalQuestion
      title={text('labels-ask')}
      confirm={text('delete')}
      isOpen={isOpen}
      isBusy={deletion.isPending}
      onClose={onClose}
      onConfirm={() => {
        onClose();
        deletion.mutate({ id, name });
      }}
    >
      <p>{text('workflow-ask', { name })}</p>
      <p>{text('workflow-ask-documents')}</p>
    </RemovalQuestion>
  );
}

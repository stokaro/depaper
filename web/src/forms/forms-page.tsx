import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { LooseCheck } from '../parts/check-field.tsx';
import { type Deed, Deeds } from '../parts/deeds.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { EditIcon, PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { useMatchingText } from '../parts/matching.ts';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowButton } from '../parts/row-link.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { Table } from '../parts/table.tsx';
import { useSwitch } from '../parts/use-switch.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import type { Template } from './form.ts';
import styles from './forms.module.css';
import { canTurn, changeForm, formList, refresh, removeForm } from './requests.ts';

const load = async () => (await import('./editor.tsx')).Editor;
const change = async (id: number, enabled: boolean) => {
  const result = await changeForm(id, { enabled });
  return { enabled: 'enabled' in result ? result.enabled : enabled };
};

export function FormsPage() {
  const myself = useMyself();
  const { text } = useLanguage();
  const clients = useQueryClient();
  const failure = useFailureText();
  const list = useQuery(formList);
  const matches = useMatchingText();
  const phone = useNarrow('phone');
  const turning = useSwitch({ change, loadAgain: refresh, updatedAt: list.dataUpdatedAt });
  const { ref, ...stays } = useFocusStays();
  const [editing, edit] = useState<{ stored?: Template }>();
  const [asked, ask] = useState<Template>();
  const mayEdit = (one: Template) => may(myself, 'change_ocrtemplate') && one.user_access?.change;
  const mayDelete = (one: Template) => may(myself, 'delete_ocrtemplate') && one.user_access?.delete;
  const removal = useMutation({
    mutationFn: ({ id }: Template) => removeForm(id),
    onSuccess: (_, one) => {
      notify({ kind: 'good', text: text('label-deleted', { name: nameOf(one) }) });
      ask(undefined);
    },
    onError: (error) => {
      notify({ kind: 'alarm', text: failure(error) });
      ask(undefined);
    },
    onSettled: () => refresh(clients),
  });
  function open(stored?: Template) {
    ignoreSecondClick();
    edit(stored ? { stored } : {});
  }
  function deeds(one: Template) {
    const actions: Deed[] = [];
    if (mayEdit(one))
      actions.push({
        id: 'edit',
        text: text('edit'),
        label: text('label-edit', { name: nameOf(one) }),
        icon: <EditIcon />,
        run: () => open(one),
      });
    if (mayDelete(one))
      actions.push({
        id: 'delete',
        text: text('delete'),
        label: text('label-delete', { name: nameOf(one) }),
        icon: <TrashIcon />,
        run: () => {
          ignoreSecondClick();
          ask(one);
        },
      });
    return <Deeds name={nameOf(one)} deeds={actions} />;
  }
  function status(one: Template) {
    const value = turning.isOn(one);
    return (
      <span className={styles.row}>
        {mayEdit(one) && canTurn(one, myself.user) && (
          <LooseCheck
            label={text('mail-turn-on', { name: nameOf(one) })}
            value={value}
            onChange={(next) => turning.turn(one, next)}
          />
        )}
        {text(turning.isUnknown(one) ? 'workflow-unknown' : value ? 'workflow-on' : 'workflow-off')}
      </span>
    );
  }
  const data = list.data;
  const counts = new Map<string, number>();
  for (const one of data ?? []) counts.set(one.name, (counts.get(one.name) ?? 0) + 1);
  function nameOf(one: Template) {
    return (counts.get(one.name) ?? 0) > 1 ? `${one.name} · #${one.id}` : one.name;
  }
  return (
    <Page
      title={text('title-ocr-templates')}
      actions={
        may(myself, 'add_ocrtemplate') && (
          <ActionButton onPress={() => open()}>
            <PlusIcon />
            {text('new-ocr-template')}
          </ActionButton>
        )
      }
    >
      {list.isPending && <Loading />}
      {list.error && <Failure error={list.error} onRetry={() => void list.refetch()} />}
      {data?.length === 0 && (
        <EmptyState title={text('forms-empty')}>
          <p>{text('forms-help')}</p>
        </EmptyState>
      )}
      <div
        ref={(node) => {
          ref.current = node;
        }}
        {...stays}
      >
        {data && data.length > 0 && (
          <Table<Template>
            label={text('title-ocr-templates')}
            items={data}
            columns={[
              {
                title: text('name'),
                cell: (one) => (
                  <div>
                    {mayEdit(one) ? (
                      <RowButton className={styles.open} onClick={() => open(one)} dir="auto">
                        {nameOf(one)}
                      </RowButton>
                    ) : (
                      <span dir="auto">{nameOf(one)}</span>
                    )}
                    {phone && (
                      <>
                        <p>{matches(one)}</p>
                        <p>{`${text('forms-zones')} · ${one.zones.length}`}</p>
                        {status(one)}
                      </>
                    )}
                  </div>
                ),
              },
              ...(phone
                ? []
                : [
                    { title: text('matching'), cell: matches },
                    { title: text('forms-zones'), isNumber: true, cell: (one: Template) => one.zones.length },
                    { title: text('workflow-state'), cell: status },
                  ]),
              ...(data.some((one) => mayEdit(one) || mayDelete(one))
                ? [{ title: text('labels-actions'), cell: deeds }]
                : []),
            ]}
          />
        )}
      </div>
      <LaterDialog load={load} stored={editing?.stored} isOpen={!!editing} onClose={() => edit(undefined)} />
      <RemovalQuestion
        title={text('labels-ask')}
        confirm={text('delete')}
        isOpen={!!asked}
        isBusy={removal.isPending}
        onClose={() => ask(undefined)}
        onConfirm={() => {
          if (asked) removal.mutate(asked);
        }}
      >
        <p>{text('forms-delete', { name: asked ? nameOf(asked) : '' })}</p>
        <p>{text('labels-ask-documents')}</p>
      </RemovalQuestion>
    </Page>
  );
}

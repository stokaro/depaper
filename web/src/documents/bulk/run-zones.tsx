import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../../api/client.ts';
import { ChoiceField, type Typed } from '../../parts/choice-fields.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useLanguage } from '../../text/language.tsx';
import type { useFormChoices } from './manual.ts';
import { newsFor, useSending } from './use-sending.ts';

type Choices = ReturnType<typeof useFormChoices>;
type Question = Omit<Parameters<typeof RemovalQuestion>[0], 'title' | 'confirm' | 'children' | 'onConfirm'>;
interface Props extends Question {
  choices: Choices;
  count: number;
  versions?: Document['versions'];
  onRun: (template: number | null, version: number | null) => void;
}

export function RunZones({ choices, count, versions, onRun, ...question }: Props) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const [stored] = useState(choices);
  const [files] = useState(versions);
  const [template, setTemplate] = useState<number | null>(0);
  const [version, setVersion] = useState<number | null>(files?.[0]?.id ?? null);
  const [typed, setTyped] = useState<Typed>();
  const [fileText, setFileText] = useState<Typed>();
  const [checking, setChecking] = useState(false);
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState<unknown>();
  const closed = useRef(false);
  useLayoutEffect(() => {
    closed.current = false;
    return () => {
      closed.current = true;
    };
  }, []);
  const selected = stored.find((one) => one.id === template);
  const busy = checking || !!question.isBusy;
  const hasVersions = (files?.length ?? 0) > 1;
  const missing =
    choices.length === 0 || changed || (!!selected && !choices.some((one) => one.id === selected.id));
  const invalid = !!typed || !!fileText || (!selected && template !== 0) || (hasVersions && version === null);
  const run = async () => {
    if (busy || missing || invalid) return;
    setError(undefined);
    if (selected) {
      setChecking(true);
      try {
        const latest = body(
          await api.GET('/api/ocr_templates/{id}/', { params: { path: { id: selected.id } } }),
        );
        if (closed.current) return;
        if (JSON.stringify(latest) !== JSON.stringify(selected)) {
          setChanged(true);
          void queries.invalidateQueries({ queryKey: ['ocr-templates'] });
          return;
        }
      } catch (reason) {
        if (reason instanceof RequestError && (reason.kind === 'forbidden' || reason.kind === 'missing')) {
          queries.setQueryData<Choices>(['ocr-templates', 'run'], (previous) =>
            previous?.filter((one) => one.id !== selected.id),
          );
          void queries.invalidateQueries({ queryKey: ['ocr-templates'] });
          if (!closed.current) setChanged(true);
        } else if (!closed.current) setError(reason);
        return;
      } finally {
        if (!closed.current) setChecking(false);
      }
    }
    onRun(selected?.id ?? null, hasVersions ? version : null);
  };
  const visible = new Set(choices.map((one) => one.id));
  const templates = [
    { id: 0, name: text('zones-match') },
    ...stored
      .filter((one) => visible.has(one.id) && (!changed || one.id !== template))
      .map(({ id, name }) => ({ id, name: `${name} · #${id}` })),
  ];
  return (
    <RemovalQuestion
      {...question}
      title={text('zones-question', { count })}
      confirm={text('zones-confirm')}
      isBusy={busy || missing || invalid}
      onConfirm={() => void run()}
    >
      <ChoiceField<number>
        items={templates}
        label={text('zones-template')}
        value={missing ? null : template}
        onChange={setTemplate}
        typed={typed}
        onTyped={setTyped}
        isReadOnly={busy || changed}
      />
      {hasVersions && files && (
        <ChoiceField<number>
          items={files.map((file) => {
            const label = file.is_root
              ? text('zones-original')
              : text('zones-version-name', { number: file.version_index ?? file.id });
            return {
              id: file.id,
              name: [file.version_label, label, `#${file.id}`].filter(Boolean).join(' · '),
            };
          })}
          label={text('zones-version')}
          value={version}
          onChange={setVersion}
          typed={fileText}
          onTyped={setFileText}
          isReadOnly={busy || changed}
        />
      )}
      <p>{text(hasVersions ? 'zones-replace-one' : 'zones-replace')}</p>
      {selected && !missing && (
        <Message kind="info">{text(selected.enabled ? 'zones-force' : 'zones-disabled')}</Message>
      )}
      {missing && <Message kind="alarm">{text('zones-changed')}</Message>}
      {error != null && <Failure error={error} />}
    </RemovalQuestion>
  );
}

interface One {
  choices: Choices;
  document: Document;
  hasDraft: boolean;
  isOpen: boolean;
  onClose: () => void;
}

export function ReadForm({ document: { id, title, versions }, hasDraft, choices, isOpen, onClose }: One) {
  const { text } = useLanguage();
  const [agreed, setAgreed] = useState(false);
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
  if (hasDraft && !agreed)
    return (
      <RemovalQuestion
        isOpen={isOpen}
        title={text('zones-unsaved')}
        confirm={text('zones-continue')}
        onConfirm={() => setAgreed(true)}
        onClose={close}
      >
        <p>{text('zones-draft')}</p>
      </RemovalQuestion>
    );
  const { target } = sending;
  return (
    <RunZones
      choices={choices}
      count={1}
      versions={versions}
      isOpen={isOpen}
      isBusy={sending.isBusy || !target?.count}
      error={sending.error}
      change={newsFor(sending, new Map([[id, title]]), text)}
      onRun={(template, version) =>
        target && sending.send({ kind: 'zones', template, single: { id, version } }, target)
      }
      onClose={close}
    />
  );
}

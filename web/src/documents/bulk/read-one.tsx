import { useEffect, useEffectEvent } from 'react';
import type { Document } from '../../api/client.ts';
import { useLanguage } from '../../text/language.tsx';
import { ReadQuestion } from './read-question.tsx';
import { newsFor, useSending } from './use-sending.ts';

export interface ReadOneProps {
  document: Pick<Document, 'id' | 'title'>;
  isOpen: boolean;
  onClose: () => void;
}

/** Reads the document of the open page again, after the same question as for many. */
export function ReadOne({ document: { id, title }, isOpen, onClose }: ReadOneProps) {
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
    <ReadQuestion
      count={1}
      isOpen={isOpen}
      isBusy={sending.isBusy || !target?.count}
      error={sending.error}
      change={newsFor(sending, new Map([[id, title]]), text)}
      onConfirm={() => target && sending.send({ kind: 'read' }, target)}
      onClose={close}
    />
  );
}

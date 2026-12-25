import { useState } from 'react';
import type { Document } from '../../api/client.ts';
import type { Typed } from '../../parts/choice-fields.tsx';
import { Message } from '../../parts/message.tsx';
import { usePeople } from '../../parts/people.ts';
import { QuestionChange } from '../../parts/removal-question.tsx';
import { noSharing, type Sharing, type SharingTyped } from '../../parts/sharing.ts';
import { SharingDialog, type SharingWay } from '../../parts/sharing-dialog.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';

/** The owner and the shared access of many documents. It always asks, so it is its own question. */
export function BulkAccessDialog({
  count,
  known,
  isBusy,
  error,
  change,
  onSend,
  onClose,
}: {
  /** Undefined while the selection is compared with the list. */
  count: number | undefined;
  /** The documents that the page knows. The selection can have more. */
  known: readonly Pick<Document, 'owner'>[];
  isBusy: boolean;
  error: unknown;
  /** The number of documents is another one now, see `RemovalQuestion`. */
  change: { count: number; text: string } | undefined;
  onSend: (sharing: Sharing, way: SharingWay) => void;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const people = usePeople();
  const [value, setValue] = useState<Sharing>(noSharing);
  const [typed, setTyped] = useState<SharingTyped>({});
  const [way, onWay] = useState<SharingWay>('merge');
  const [hasTried, setTried] = useState(false);
  const isOpenEntry = Object.keys(typed).length > 0;
  const hasUnknown = count === undefined || count > known.length;
  /** With the present access, only documents without an owner get one. */
  const isGivenAway =
    hasUnknown || known.some(({ owner }) => owner === null || (way === 'replace' && owner === user.id));
  return (
    <SharingDialog
      target={{ count: count ?? 0, way, onWay }}
      isOpen
      onClose={onClose}
      onSave={() => {
        setTried(isOpenEntry);
        if (!isOpenEntry && count) onSend(value, way);
      }}
      isSaving={isBusy}
      error={error ?? undefined}
      fields={
        count === undefined
          ? undefined
          : {
              value,
              onChange: (field, next) => setValue((before) => ({ ...before, [field]: next })),
              typed,
              onTyped: (field, next: Typed | undefined) =>
                setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
              people,
              isReadOnly: isBusy,
              ...(isGivenAway && { storedOwner: null }),
            }
      }
    >
      {change && <QuestionChange key={change.count}>{change.text}</QuestionChange>}
      {hasTried && isOpenEntry && <Message kind="alarm">{text('access-incomplete')}</Message>}
    </SharingDialog>
  );
}

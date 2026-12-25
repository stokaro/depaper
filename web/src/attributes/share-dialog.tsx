import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState } from 'react';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { noSharing, type Sharing, type SharingTyped, writeSharing } from '../parts/sharing.ts';
import { SharingDialog, type SharingWay } from '../parts/sharing-dialog.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { changeLabels, type LabelKind, loadLabelsAgain } from './kinds.ts';
import type { LabelRow } from './rows.ts';

interface ShareDialogProps {
  kind: LabelKind;
  /** The chosen entries. The request names exactly these. */
  rows: readonly LabelRow[];
  isOpen: boolean;
  onClose: () => void;
}

/** Sets the owner and the shared access of many labels at once. */
export function ShareDialog(props: ShareDialogProps) {
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ kind, rows, onClose }: ShareDialogProps) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const people = usePeople();
  // The list behind the dialog can load again, and the user has decided about these entries.
  const [chosen] = useState(rows);
  const [value, setValue] = useState<Sharing>(noSharing);
  const [typed, setTyped] = useState<SharingTyped>({});
  const [hasTried, setTried] = useState(false);
  const [way, onWay] = useState<SharingWay>('merge');
  const isOpenEntry = Object.keys(typed).length > 0;
  const { user } = useMyself();
  const owners = chosen.map(({ label }) => label.owner ?? null);
  /** With the present access, only entries without an owner get one. */
  const givenAway = owners.find((owner) => owner === null || (way === 'replace' && owner === user.id));
  /** The last save was complete, but the user has changed something since then. */
  const [hasMore, setMore] = useState(false);
  const entries = { value, way, typed };
  const current = useRef(entries);
  useLayoutEffect(() => {
    current.current = entries;
  });
  const save = useMutation({
    mutationFn: ({ value, way }: Pick<typeof entries, 'value' | 'way'>) => {
      const { owner, set_permissions: permissions } = writeSharing(value);
      return changeLabels(
        kind,
        chosen.map(({ id }) => id),
        {
          operation: 'set_permissions',
          merge: way === 'merge',
          // Together with the present access, an empty owner changes nothing.
          ...(owner !== undefined && { owner }),
          ...(permissions && { permissions }),
        },
      );
    },
    onSuccess: async ({ changed, hidden }, sent) => {
      await loadLabelsAgain(queries, kind).catch(() => {});
      const done = text('labels-shared', { count: changed.length });
      const gone = hidden.length > 0 && text('labels-hidden', { count: hidden.length });
      notify({ kind: 'good', text: gone ? `${done} ${gone}` : done });
      const now = current.current;
      const isSame = now.value === sent.value && now.way === sent.way && !Object.keys(now.typed).length;
      setMore(!isSame);
      if (isSame) onClose();
    },
  });
  return (
    <SharingDialog
      target={{ count: chosen.length, way, onWay }}
      isOpen
      onClose={onClose}
      onSave={() => {
        setTried(isOpenEntry);
        if (isOpenEntry) return;
        setMore(false);
        save.mutate(entries);
      }}
      isSaving={save.isPending}
      error={save.error ?? undefined}
      fields={{
        value,
        onChange: (field, next) => setValue((before) => ({ ...before, [field]: next })),
        typed,
        onTyped: (field, next: Typed | undefined) =>
          setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
        people,
        ...(givenAway !== undefined && { storedOwner: givenAway }),
      }}
    >
      {hasMore && <Message kind="info">{text('label-has-more')}</Message>}
      {hasTried && isOpenEntry && <Message kind="alarm">{text('access-incomplete')}</Message>}
    </SharingDialog>
  );
}

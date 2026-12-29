import { useQuery } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useState, useSyncExternalStore } from 'react';
import { useLocation } from 'react-router';
import { api, body } from '../../api/client.ts';
import { notify } from '../../notices/store.ts';
import { ActionButton } from '../../parts/button.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { isBelow } from '../../parts/here.ts';
import { hasOtherEntries } from '../../parts/unsaved.tsx';
import { useLanguage } from '../../text/language.tsx';
import {
  askedToClose,
  askToClose,
  type Closing,
  openDocuments,
  storageFailed,
  subscribeToOpen,
} from './kept.ts';
import { closeDocuments, compareWith } from './list.ts';
import { saveKept } from './save-kept.ts';
import { useSaver } from './use-saver.ts';

const idsOf = (closing: Closing): readonly number[] =>
  typeof closing === 'object' ? closing.ids : openDocuments().map(({ id }) => id);

const changedOf = (closing: Closing) =>
  openDocuments().filter(({ id, entries }) => entries && idsOf(closing).includes(id));

/**
 * What the open documents need on each page: their questions, their way to the server, and news about the ones
 * that are not on the screen.
 */
export function OpenDocumentsHost({ onSignOut }: { onSignOut: () => void }) {
  const { text } = useLanguage();
  useSaver();
  const cannotStore = useSyncExternalStore(subscribeToOpen, storageFailed);
  useEffect(() => {
    if (cannotStore) return notify({ kind: 'alarm', text: text('open-storage') });
  }, [cannotStore, text]);
  const documents = useSyncExternalStore(subscribeToOpen, openDocuments);
  const asked = useSyncExternalStore(subscribeToOpen, askedToClose);
  const ids = documents.map(({ id }) => id).toSorted((one, other) => one - other);
  // A change of a document loads this again, together with the lists.
  const { data } = useQuery({
    queryKey: ['documents', 'open', ids],
    queryFn: async ({ signal }) => {
      const query = { id__in: ids.join(), fields: 'id,title', page_size: 100 };
      const { results } = body(await api.GET('/api/documents/', { params: { query }, signal }));
      return { ids, titles: new Map(results.map(({ id, title }) => [id, title ?? ''])) };
    },
    enabled: ids.length > 0,
  });
  const { pathname } = useLocation();
  const compare = useEffectEvent((ids: readonly number[], titles: ReadonlyMap<number, string>) => {
    // The open page checks its own access. Keep it even if the list refresh comes first.
    compareWith(
      ids.filter((id) => !isBelow(pathname, `/documents/${id}`)),
      titles,
    );
  });
  useEffect(() => {
    if (data) compare(data.ids, data.titles);
  }, [data]);

  const finish = (closing: Closing) => {
    askToClose(undefined);
    if (closing === 'sign-out') onSignOut();
    else closeDocuments(idsOf(closing));
  };
  const isNeeded = !!asked && (changedOf(asked).length > 0 || (asked === 'sign-out' && hasOtherEntries()));
  // Nothing gets lost, so nobody has to answer.
  useEffect(() => {
    if (asked && !isNeeded) finish(asked);
  });
  return <CloseQuestion asked={isNeeded ? asked : undefined} onYes={finish} />;
}

function CloseQuestion({ asked, onYes }: { asked: Closing | undefined; onYes: (closing: Closing) => void }) {
  const { text } = useLanguage();
  const [isSaving, setSaving] = useState(false);
  /** The words stay while the dialog goes away. */
  const [last, setLast] = useState<{ closing: Closing; changed: ReturnType<typeof changedOf> }>();
  const now = asked && changedOf(asked);
  if (
    asked &&
    now &&
    (asked !== last?.closing ||
      now.length !== last.changed.length ||
      now.some((one, index) => one !== last.changed[index]))
  )
    setLast({ closing: asked, changed: now });
  const { closing = 'all', changed = [] } = last ?? {};
  const only = typeof closing === 'object' ? changed[0] : undefined;
  const isSignOut = closing === 'sign-out';
  const stay = () => {
    askToClose(undefined);
    if (typeof closing === 'object') closing.stay?.();
  };
  const saveAndClose = async (id: number) => {
    setSaving(true);
    const isSaved = await saveKept(id);
    setSaving(false);
    if (isSaved) onYes(closing);
    else stay();
  };
  const title = only && (only.title || text('untitled', { id: String(only.id) }));
  return (
    <Dialog
      isAlert
      title={
        title
          ? text('open-ask', { title })
          : !isSignOut
            ? text('open-ask-all')
            : changed.length
              ? text('open-ask-sign-out')
              : text('unsaved-title')
      }
      isOpen={asked !== undefined}
      onClose={isSaving ? undefined : stay}
      actions={
        <>
          <ActionButton main isDisabled={isSaving} onPress={stay}>
            {text('unsaved-stay')}
          </ActionButton>
          {only && !only.isMissing && (
            <ActionButton isDisabled={isSaving} onPress={() => saveAndClose(only.id)}>
              {text(isSaving ? 'saving' : 'open-save')}
            </ActionButton>
          )}
          <ActionButton isDisabled={isSaving} onPress={() => onYes(closing)}>
            {text(isSignOut ? 'open-sign-out' : 'open-leave')}
          </ActionButton>
        </>
      }
    >
      {isSignOut && hasOtherEntries() && <p>{text('unsaved-reason')}</p>}
      {changed.length > 0 && <p>{text('open-ask-reason', { count: changed.length })}</p>}
      {!only && changed.length > 0 && (
        <ul>
          {changed.map(({ id, title }) => (
            <li key={id}>
              <bdi>{title || text('untitled', { id: String(id) })}</bdi>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

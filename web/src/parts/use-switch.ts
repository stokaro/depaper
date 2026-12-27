import { type QueryClient, useMutation, useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { isAway } from '../api/failure.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { notify } from '../notices/store.ts';
import { useApp } from '../start/app.tsx';
import { useFailureText } from './message.tsx';

interface Switched {
  id: number;
  name: string;
  enabled: boolean;
}

interface State {
  isOn: boolean;
  /** No answer came, so the server can have the wish or not. */
  isUnknown: boolean;
  /** When the server has answered, or when nobody waits for it any more. A list that is newer than this knows it. */
  at: number;
}

/**
 * Turns the entries of a list on and off at once, and sends nothing else.
 *
 * - **The last press counts.** One that comes while the server works on the one before is sent right after it. So
 *   somebody who has turned on the wrong entry can always take it back.
 * - **The box never goes back to an old value by itself.** It shows the answer of the server until the list is
 *   newer, also if the list does not load. Without an answer, `isUnknown` says that nobody knows.
 */
export function useSwitch({
  change,
  loadAgain,
  updatedAt,
}: {
  /** The answer of the server has the new state. */
  change: (id: number, enabled: boolean) => Promise<{ enabled: boolean }>;
  loadAgain: (queries: QueryClient) => Promise<unknown>;
  /** `dataUpdatedAt` of the list. */
  updatedAt: number;
}) {
  const queries = useQueryClient();
  const { language } = useApp();
  const failureText = useFailureText();
  const [states, setStates] = useState<ReadonlyMap<number, State>>(new Map());
  /** The last wish for each entry that the server is working on. */
  const wishes = useRef(new Map<number, boolean>());
  const { mutateAsync } = useMutation({
    mutationFn: ({ id, enabled }: Switched) => change(id, enabled),
  });
  const show = (id: number, state: State | undefined) =>
    setStates((before) => {
      const next = new Map(before);
      if (state) next.set(id, state);
      else next.delete(id);
      return next;
    });

  const send = async ({ id, name }: Switched) => {
    let sent: boolean | undefined;
    while (wishes.current.get(id) !== sent) {
      sent = wishes.current.get(id) ?? false;
      try {
        const { enabled } = await mutateAsync({ id, name, enabled: sent });
        if (wishes.current.get(id) === sent) show(id, { isOn: enabled, isUnknown: false, at: Date.now() });
      } catch (error) {
        const isUnknown = isAway(error);
        notify({
          kind: 'alarm',
          text: language.current().text(isUnknown ? 'label-save-open' : 'label-not-saved', { name }),
          ...(!isUnknown && { details: detailsOf(error) || failureText(error) }),
        });
        // After a refusal, the value of the list is still right.
        if (wishes.current.get(id) === sent)
          show(id, isUnknown ? { isOn: sent, isUnknown, at: Date.now() } : undefined);
      }
    }
    wishes.current.delete(id);
    await loadAgain(queries);
  };

  const stateOf = (id: number): State | undefined => {
    const state = states.get(id);
    return state && state.at < updatedAt ? undefined : state;
  };
  return {
    isOn: ({ id, enabled }: Switched) => stateOf(id)?.isOn ?? enabled,
    /** Nobody knows whether the server has the last wish. The page loads the list again by itself. */
    isUnknown: ({ id }: Switched) => stateOf(id)?.isUnknown ?? false,
    turn: (entry: Switched, enabled: boolean) => {
      const isSending = wishes.current.has(entry.id);
      wishes.current.set(entry.id, enabled);
      show(entry.id, { isOn: enabled, isUnknown: false, at: Number.POSITIVE_INFINITY });
      if (!isSending) void send(entry);
    },
  };
}

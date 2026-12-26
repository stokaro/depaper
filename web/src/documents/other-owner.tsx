import { ActionButton } from '../parts/button.tsx';
import { Message } from '../parts/message.tsx';
import type { People } from '../parts/people.ts';
import type { Sharing } from '../parts/sharing.ts';
import { useLanguage } from '../text/language.tsx';
import { conflicts, type Draft, edit, keepOwn } from './draft.ts';

/** Somebody else has given the object another owner while the dialog was open. The user decides which one counts. */
export function OtherOwner({
  draft,
  onDraft,
  people,
}: {
  draft: Draft<Sharing>;
  onDraft: (draft: Draft<Sharing>) => void;
  people: People;
}) {
  const { text } = useLanguage();
  if (!conflicts(draft).includes('owner')) return null;
  const { owner } = draft.stored;
  const name = () => {
    if (owner === null) return text('filter-no-owner');
    if (owner === people.myself.id) return people.myself.name;
    return people.users?.get(owner)?.name ?? text('private');
  };
  return (
    <Message
      kind="alarm"
      actions={
        <>
          <ActionButton onPress={() => onDraft(edit(draft, 'owner', owner))}>
            {text('conflict-take')}
          </ActionButton>
          <ActionButton onPress={() => onDraft(keepOwn(draft, 'owner', owner))}>
            {text('conflict-keep')}
          </ActionButton>
        </>
      }
    >
      {text('access-other-owner', { owner: name() })}
    </Message>
  );
}

import { useState } from 'react';
import { LaterPart } from '../../parts/later-part.tsx';
import { useMyself } from '../../start/app.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import type { ChangeFilters } from './filter-bar.tsx';
import { FieldsPopover, MenuFrame } from './menu-frame.tsx';
import { readSharing, type SharingChoice, type SharingKind, writeSharing } from './sharing.ts';

const loadPanel = async () => (await import('./sharing-panel.tsx')).SharingPanel;

/** For the user, and for the users of an address or of the view of somebody else. */
const labels = {
  all: ['sharing-all', 'sharing-all'],
  of: ['sharing-mine', 'sharing-of'],
  'not-of': ['sharing-with-me', 'sharing-not-of'],
  'shared-by': ['sharing-by-me', 'sharing-by'],
  nobody: ['filter-no-owner', 'filter-no-owner'],
} as const satisfies Record<SharingKind, readonly [MessageId, MessageId]>;

/** Says a choice in words. "Mine" is only right for the own number. */
export function useSharingWords(names: Names['owner']) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const isMine = ({ users }: Pick<SharingChoice, 'users'>) => users.length === 1 && users[0] === user.id;
  const nameOf = (id: number) => names?.get(id)?.name ?? text('gone-or-private', { id: String(id) });
  const wordsOf = (choice: Pick<SharingChoice, 'kind' | 'users'>) => {
    const [mine, others] = labels[choice.kind];
    if (!choice.users.length || isMine(choice)) return text(mine);
    return text(others as 'sharing-of', { names: choice.users.map(nameOf).join(', ') });
  };
  /** The same for the button, which is called "Owner" already. */
  const shortWordsOf = (choice: Pick<SharingChoice, 'kind' | 'users'>) => {
    if (isMine(choice)) return wordsOf(choice);
    const all = choice.users.map(nameOf).join(', ');
    if (choice.kind === 'not-of') return text('filter-not', { name: all });
    return choice.kind === 'of' ? all : wordsOf(choice);
  };
  return { isMine, wordsOf, shortWordsOf };
}

/** Whose documents the list has, and who else sees them (#149). */
export function SharingMenu({
  filters,
  names,
  onChange,
}: {
  filters: Filters;
  names: Names;
  onChange: ChangeFilters;
}) {
  const { text } = useLanguage();
  const [isOpen, setOpen] = useState(false);
  const { shortWordsOf } = useSharingWords(names.owner);
  const { choice, names: own, replaced } = readSharing(filters);
  const isOnlyHidden = choice.kind === 'all' && choice.hidesUnowned;
  const label = text('column-owner');
  return (
    <MenuFrame
      label={label}
      says={isOnlyHidden ? text('filter-any-owner') : shortWordsOf(choice)}
      isActive={own.length > 0}
      isOpen={isOpen}
      onOpenChange={setOpen}
      onClear={() => onChange(own, {})}
    >
      <FieldsPopover label={text('filter-of', { name: label })}>
        <LaterPart
          load={loadPanel}
          choice={choice}
          names={names.owner}
          onChange={(next: SharingChoice) => onChange(replaced ?? own, writeSharing(next))}
        />
      </FieldsPopover>
    </MenuFrame>
  );
}

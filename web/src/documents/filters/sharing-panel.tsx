import { useId, useState } from 'react';
import { may } from '../../pages/table.ts';
import { CheckField } from '../../parts/check-field.tsx';
import type { Typed } from '../../parts/choice-fields.tsx';
import { ManyField } from '../../parts/many-field.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import type { Names } from '../names.ts';
import { canHide, type SharingChoice } from './sharing.ts';
import { useSharingWords } from './sharing-menu.tsx';
import styles from './sharing-panel.module.css';

export function SharingPanel({
  choice,
  names,
  onChange,
}: {
  choice: SharingChoice;
  names: Names['owner'];
  onChange: (choice: SharingChoice) => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { isMine, wordsOf } = useSharingWords(names);
  const [typed, setTyped] = useState<Typed>();
  const group = useId();
  const { kind, users, hidesUnowned } = choice;
  const me = [myself.user.id];
  const usual: Pick<SharingChoice, 'kind' | 'users'>[] = [
    { kind: 'all', users: [] },
    { kind: 'of', users: me },
    { kind: 'not-of', users: me },
    { kind: 'shared-by', users: me },
    { kind: 'nobody', users: [] },
  ];
  // Other owners, or the view of somebody else. It must not look as if it were about this user.
  const isUsual = !users.length || isMine(choice);
  const entries = isUsual ? usual : [...usual, { kind, users }];
  const isChosen = (entry: Pick<SharingChoice, 'kind' | 'users'>) =>
    entry.kind === kind && entry.users.join() === users.join();
  return (
    <div className={styles.panel}>
      <fieldset className={styles.kinds}>
        <legend>{text('sharing-documents')}</legend>
        {entries.map((entry) => (
          <label key={`${entry.kind} ${entry.users}`}>
            <input
              type="radio"
              name={group}
              checked={isChosen(entry)}
              onChange={() => onChange({ ...entry, hidesUnowned: hidesUnowned && canHide(entry) })}
            />
            <span dir="auto">{wordsOf(entry)}</span>
          </label>
        ))}
      </fieldset>
      {canHide(choice) && (
        <CheckField
          label={text('sharing-hide-unowned')}
          value={hidesUnowned}
          onChange={(next) => onChange({ ...choice, hidesUnowned: next })}
        />
      )}
      {may(myself, 'view_user') && (
        <ManyField
          label={text('sharing-owners')}
          value={kind === 'of' ? [...users] : []}
          onChange={(next) =>
            onChange({ kind: next.length ? 'of' : 'all', users: next, hidesUnowned: false })
          }
          typed={typed}
          onTyped={setTyped}
          items={names && [...names.values()]}
          hidden={(count) => text('unknown-users', { count })}
          empty={text('sharing-no-owners')}
        />
      )}
    </div>
  );
}

import type { ReactNode } from 'react';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import styles from './deeds.module.css';
import { MoreIcon } from './icons.tsx';
import { useNarrow } from './media.ts';
import { Action, MenuOf } from './menu.tsx';

/** One thing that a user can do with an entry. */
export interface Deed {
  id: string;
  /** The words in the menu. */
  text: string;
  /** With the name of the entry, for a button that has only a sign. */
  label: string;
  icon: ReactNode;
  /** Why it does nothing here. */
  reason?: string | undefined;
  run: () => void;
}

/** The buttons of an entry. A phone has room for one, so it opens a menu. */
export function Deeds({ name, deeds }: { name: string; deeds: Deed[] }) {
  const { text } = useLanguage();
  const isPhone = useNarrow('phone');
  if (!deeds.length) return null;
  if (!isPhone) {
    return (
      <span className={styles.actions}>
        {deeds.map(({ id, label, icon, reason, run }) => (
          <IconButton key={id} label={label} icon={icon} reason={reason} onPress={run} />
        ))}
      </span>
    );
  }
  const reasons = [...new Set(deeds.flatMap(({ reason }) => reason ?? []))];
  return (
    <MenuOf
      aria-label={text('label-actions', { name })}
      button={<IconButton label={text('label-actions', { name })} icon={<MoreIcon />} />}
      before={reasons.length > 0 && <p className={styles.why}>{reasons.join(' ')}</p>}
      disabledKeys={deeds.filter(({ reason }) => reason).map(({ id }) => id)}
    >
      {deeds.map(({ id, text: words, icon, run }) => (
        <Action key={id} id={id} icon={icon} onAction={run}>
          {words}
        </Action>
      ))}
    </MenuOf>
  );
}

import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { AlarmIcon, CheckIcon, ServerIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { loadStatusDialog, mayWatch } from './access.ts';
import { worstOf } from './parts.ts';
import { systemStatusQuery } from './queries.ts';
import styles from './status.module.css';
import { useIsLive } from './use-live.ts';

const marks = {
  OK: { name: 'server-state-good', icon: <CheckIcon />, style: styles.good },
  WARNING: { name: 'server-state-warning', icon: <AlarmIcon />, style: styles.warning },
  ERROR: { name: 'server-state-problem', icon: <AlarmIcon />, style: styles.problem },
  loading: { name: 'server-state-loading', icon: <ServerIcon />, style: undefined },
} as const;

/** Opens the state of the server, and says already here whether something is wrong. */
export function StatusButton() {
  const { text } = useLanguage();
  const myself = useMyself();
  const isAllowed = mayWatch(myself);
  const { data, isError } = useQuery({ ...systemStatusQuery(false), enabled: isAllowed });
  const isLive = useIsLive();
  const [isOpen, setOpen] = useState(false);
  if (!isAllowed) return null;
  // Without an answer, nobody knows whether the server is fine.
  const { name, icon, style } = marks[data ? worstOf(data, isLive) : isError ? 'ERROR' : 'loading'];
  return (
    <>
      <ActionButton onPress={() => setOpen(true)}>
        <span className={style}>{icon}</span>
        {text('server-state')}
        <span className={styles.unseen}>{text(name)}</span>
      </ActionButton>
      <LaterDialog load={loadStatusDialog} isOpen={isOpen} onClose={() => setOpen(false)} />
    </>
  );
}

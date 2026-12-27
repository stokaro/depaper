import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { AlarmIcon, CheckIcon, ServerIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { useApp, useMyself } from '../start/app.tsx';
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
  // Without UI settings the server can still grant read-only access to the status.
  const limited = useApp().failure?.kind === 'forbidden';
  const isAllowed = mayWatch(myself);
  const [isOpen, setOpen] = useState(false);
  const { data, isError } = useQuery({
    ...systemStatusQuery(isAllowed && !isOpen),
    enabled: isAllowed || limited,
  });
  const isLive = useIsLive();
  if (!isAllowed && !(limited && data && !isError)) return null;
  // Without an answer, nobody knows whether the server is fine.
  const { name, icon, style } = marks[isError ? 'ERROR' : data ? worstOf(data, isLive) : 'loading'];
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

import type { ReactNode } from 'react';
import { ListChanging } from '../api/all-pages.ts';
import { RequestError } from '../api/failure.ts';
import type { MessageId, Translate } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import styles from './message.module.css';
import { AlarmIcon, CheckIcon, InfoIcon } from './start-icons.tsx';

const icons = { good: CheckIcon, info: InfoIcon, alarm: AlarmIcon };

interface MessageProps {
  kind: keyof typeof icons;
  children: ReactNode;
  /** Buttons or links after the text. */
  actions?: ReactNode;
}

/** Tells something at the place on the page that it is about. A screen reader reads it when it appears. */
export function Message({ kind, children, actions }: MessageProps) {
  const Icon = icons[kind];
  return (
    <div className={`${styles.message} ${styles[kind]}`} role={kind === 'alarm' ? 'alert' : 'status'}>
      <Icon />
      <div className={styles.text}>{children}</div>
      {actions && <div className={styles.actions}>{actions}</div>}
    </div>
  );
}

const texts = {
  away: 'failure-away',
  'signed-out': 'failure-signed-out',
  forbidden: 'failure-forbidden',
  missing: 'failure-missing',
  refused: 'failure-refused',
  'too-large': 'failure-too-large',
  busy: 'failure-busy',
  full: 'failure-full',
  broken: 'failure-broken',
} as const satisfies Record<string, MessageId>;

/** What went wrong, and what the user can do. */
export const textOfFailure = (error: unknown, text: Translate): string => {
  if (error instanceof ListChanging) return text('failure-list-changing');
  return text(error instanceof RequestError ? texts[error.kind] : 'failure-here');
};

export function useFailureText(): (error: unknown) => string {
  const { text } = useLanguage();
  return (error) => textOfFailure(error, text);
}

/** These reasons belong to the whole request, and all others to the field or filter with this name. */
const general = ['detail', 'non_field_errors', 'error'];

/** The words of the server about an error, in English. */
function serverWords(error: unknown): string[] {
  const reasons = error instanceof RequestError ? Object.entries(error.reasons) : [];
  return reasons.map(([field, reason]) => (general.includes(field) ? reason : `${field}: ${reason}`));
}

/** Stands where a part of the page failed. Trying again must not lose anything. */
export function Failure({
  error,
  onRetry,
  children,
}: {
  error: unknown;
  onRetry?: () => void;
  /** What this means for the user, for example that the entries are still there. */
  children?: ReactNode;
}) {
  const { text } = useLanguage();
  const failureText = useFailureText();
  // The dialog of the frame says it and leads to the sign-in. Afterward this would be wrong.
  if (error instanceof RequestError && error.kind === 'signed-out') return null;
  return (
    <Message
      kind="alarm"
      actions={onRetry && <ActionButton onPress={onRetry}>{text('try-again')}</ActionButton>}
    >
      <p>{failureText(error)}</p>
      {serverWords(error).map((words) => (
        <p key={words} className={styles.words}>
          {words}
        </p>
      ))}
      {children}
    </Message>
  );
}

/** Stands in the place of a list without entries. It says why the list is empty and what to do. */
export function EmptyState({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className={styles.empty}>
      <p className={styles.emptyTitle}>{title}</p>
      {children}
    </div>
  );
}

import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';

/** Asks before documents are read again, and says what is replaced. */
export function ReadQuestion({
  count,
  ...props
}: { count: number } & Omit<Parameters<typeof RemovalQuestion>[0], 'title' | 'confirm' | 'children'>) {
  const { text } = useLanguage();
  const { auditlog_enabled } = useMyself().settings;
  return (
    <RemovalQuestion {...props} title={text('read-question', { count })} confirm={text('read-confirm')}>
      <p>{text('read-help')}</p>
      <p>
        {text('read-corrected')} {auditlog_enabled === true && text('read-history')}
      </p>
      {count > 1 && <p>{text('read-no-stop')}</p>}
    </RemovalQuestion>
  );
}

import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { daysInTrash } from '../../trash/days.ts';

/** Asks before the selected documents go to the trash, and says for how long they stay there. */
export function DeleteQuestion({
  count,
  title,
  ...props
}: {
  count: number;
  /** Of a single document. */
  title: string | undefined;
} & Omit<Parameters<typeof RemovalQuestion>[0], 'title' | 'confirm' | 'children'>) {
  const { text } = useLanguage();
  const days = daysInTrash(useMyself().settings);
  return (
    <RemovalQuestion {...props} title={text('delete-question', { count })} confirm={text('delete-confirm')}>
      {title !== undefined && <p>{title}</p>}
      <p>{text('delete-goes-to-trash', { count })}</p>
      <p>{days === undefined ? text('delete-no-days') : text('delete-days', { days })}</p>
    </RemovalQuestion>
  );
}

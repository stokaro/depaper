import { CheckField } from '../parts/check-field.tsx';
import { Message } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useLanguage } from '../text/language.tsx';
import { type Period, periods } from './requests.ts';

/** When a new link ends, and which file it gives. Both dialogs have these. */
export function NewLinkFields({
  period,
  onPeriod,
  isArchive,
  onArchive,
  hasArchive,
}: {
  period: Period;
  onPeriod: (period: Period) => void;
  isArchive: boolean;
  onArchive: (isArchive: boolean) => void;
  /** Whether there is an archive file. Nothing, if the page does not know it. */
  hasArchive: boolean | undefined;
}) {
  const { text } = useLanguage();
  return (
    <>
      <SelectField<Period>
        label={text('share-period')}
        value={period}
        onChange={onPeriod}
        groups={[
          {
            title: text('share-period'),
            options: periods.map((id) => ({
              id,
              label: id === 'never' ? text('share-never') : text('share-after', { count: Number(id) }),
            })),
          },
        ]}
      />
      <CheckField
        label={text('share-archive')}
        hint={text(hasArchive === false ? 'share-no-archive' : 'share-archive-help')}
        value={isArchive && hasArchive !== false}
        isReadOnly={hasArchive === false}
        onChange={onArchive}
      />
      {period === 'never' && <Message kind="info">{text('share-never-note')}</Message>}
    </>
  );
}

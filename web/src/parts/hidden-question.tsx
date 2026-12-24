import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';

/** Asks before something goes away that the user cannot see and could not add again. */
export function HiddenQuestion({
  entry,
  isOpen,
  onClose,
  onRemove,
}: {
  /** What the field says in the place of the names, for example "2 private tags". */
  entry: string;
  isOpen: boolean;
  onClose: () => void;
  onRemove: () => void;
}) {
  const { text } = useLanguage();
  return (
    <Dialog
      isAlert
      title={text('remove-hidden-title')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <>
          <ActionButton
            main
            onPress={() => {
              onRemove();
              onClose();
            }}
          >
            {text('remove-hidden-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <p>{text('remove-hidden-reason', { entry })}</p>
    </Dialog>
  );
}

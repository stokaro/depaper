import { useState } from 'react';
import type { Document } from '../../api/client.ts';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { FileIcon, TurnLeftIcon, TurnRightIcon } from '../../parts/icons.tsx';
import { Failure } from '../../parts/message.tsx';
import { QuestionChange, type QuestionNews } from '../../parts/removal-question.tsx';
import { useLanguage } from '../../text/language.tsx';
import { Thumbnail } from '../list/parts.tsx';
import { type QuarterTurns, turnOf } from './pages.ts';
import styles from './turn-dialog.module.css';

const turnTexts = { 0: 'turn-none', 90: 'turn-by-90', 180: 'turn-by-180', 270: 'turn-by-270' } as const;

/** Turns all pages of the selected documents. */
export function TurnDialog({
  count,
  example,
  isOpen,
  isBusy,
  error,
  change,
  onSend,
  onClose,
  onFocusLost,
}: {
  /** The number of documents. Undefined while the selection is compared with the list. */
  count: number | undefined;
  /** One of the documents. Its picture shows the turn. */
  example: Document | undefined;
  isOpen: boolean;
  isBusy: boolean;
  error: unknown;
  /** The number of documents is another one now, see `RemovalQuestion`. */
  change: QuestionNews | undefined;
  onSend: (degrees: QuarterTurns) => void;
  onClose: () => void;
  onFocusLost: () => void;
}) {
  const { text } = useLanguage();
  // Three clicks to the right are not one to the left for the eye, so the number can leave the circle.
  const [degrees, setDegrees] = useState(0);
  const turn = turnOf(degrees);
  return (
    <Dialog
      title={text('turn-question', { count: count ?? 0 })}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main isDisabled={isBusy || !count || turn === 0} onPress={() => turn && onSend(turn)}>
            {text('turn-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <QuestionChange change={change} />
      <div className={styles.choice}>
        <IconButton
          label={text('turn-left')}
          icon={<TurnLeftIcon />}
          onPress={() => setDegrees((before) => before - 90)}
        />
        <div className={styles.place}>
          <div className={styles.sheet} style={{ rotate: `${degrees}deg` }}>
            {example ? <Thumbnail document={example} /> : <FileIcon />}
          </div>
        </div>
        <IconButton
          label={text('turn-right')}
          icon={<TurnRightIcon />}
          onPress={() => setDegrees((before) => before + 90)}
        />
      </div>
      <p className={styles.result} role="status">
        {text(turnTexts[turn])}
      </p>
      <p>{text('turn-help')}</p>
      {error != null && <Failure error={error} />}
    </Dialog>
  );
}

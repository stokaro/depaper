import { useMutation } from '@tanstack/react-query';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Input, Label, TextField } from 'react-aria-components';
import { notify } from '../notices/store.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { copyText } from '../parts/copy.ts';
import fields from '../parts/fields.module.css';
import { Notes } from '../parts/fields.tsx';
import { CopyIcon, OpenIcon, TrashIcon } from '../parts/icons.tsx';
import { LabelText } from '../parts/label-text.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { deletionUncertain, shareAddress } from './requests.ts';
import styles from './shares.module.css';

/** The address for copying by hand, when the browser does not do it. */
export function AddressField({ address }: { address: string }) {
  const { text } = useLanguage();
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  return (
    <TextField className={fields.field ?? ''} value={address} isReadOnly>
      <Label className={fields.label ?? ''}>
        <LabelText>{text('share-address')}</LabelText>
      </Label>
      <Input ref={input} className={fields.input ?? ''} dir="ltr" />
      <Notes hint={text('share-copy-by-hand')} />
    </TextField>
  );
}

/** The device has a function to give something to another application. Most computers have none. */
const canGive = () => typeof navigator.share === 'function';

/**
 * One link with its actions: copy, give to another application, and delete in two steps. `name` tells the link from
 * the others for a screen reader.
 */
export function LinkLine({
  slug,
  name,
  title,
  canCopy,
  onDelete,
  children,
}: {
  slug: string;
  name: string;
  /** What another application shows with the address. */
  title: string;
  /** An address that never works again is of no use. */
  canCopy: boolean;
  /** Missing without the right. */
  onDelete: (() => Promise<void>) | undefined;
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const { language } = useApp();
  const address = shareAddress(slug, useMyself());
  const [isByHand, setByHand] = useState(false);
  const [isAsking, setAsking] = useState(false);
  const remove = useRef<HTMLButtonElement>(null);
  const deletion = useMutation({
    mutationFn: async () => onDelete?.(),
    onSuccess: () => notify({ kind: 'good', text: language.current().text('share-deleted') }),
  });
  const copy = async () => {
    try {
      await copyText(address);
      setByHand(false);
      notify({ kind: 'good', text: text('share-copied') });
    } catch {
      setByHand(true);
    }
  };
  /** The user can close the list of applications, and that is no failure. */
  const give = () => navigator.share({ title, url: address }).catch(() => {});
  return (
    <li className={styles.link}>
      <div className={styles.about}>{children}</div>
      <div className={styles.actions}>
        {canCopy && (
          <IconButton
            label={text('share-copy', { link: name })}
            icon={<CopyIcon />}
            onPress={() => void copy()}
          />
        )}
        {canCopy && canGive() && (
          <IconButton
            label={text('share-give', { link: name })}
            icon={<OpenIcon />}
            onPress={() => void give()}
          />
        )}
        {onDelete && (
          <IconButton
            label={text('share-delete', { link: name })}
            icon={<TrashIcon />}
            ref={remove}
            onPress={() => setAsking(true)}
          />
        )}
      </div>
      {isByHand && <AddressField address={address} />}
      {isAsking && (
        <Message
          kind="info"
          actions={
            <>
              <ActionButton isDisabled={deletion.isPending} onPress={() => deletion.mutate()}>
                {text('share-delete-now')}
              </ActionButton>
              <ActionButton
                autoFocus
                onPress={() => {
                  setAsking(false);
                  remove.current?.focus();
                }}
              >
                {text('cancel')}
              </ActionButton>
            </>
          }
        >
          {text('share-delete-ask')}
        </Message>
      )}
      {deletion.error &&
        (deletionUncertain(deletion.error) ? (
          <Message kind="alarm">{text('share-delete-open')}</Message>
        ) : (
          <Failure error={deletion.error} />
        ))}
    </li>
  );
}

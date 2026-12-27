import { useMutation } from '@tanstack/react-query';
import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { copyLater } from '../parts/copy.ts';
import { TextInputField } from '../parts/fields.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './profile.module.css';
import { readToken, renewToken } from './requests.ts';
import { useFocusOnStep } from './use-focus-on-step.ts';

/** Its length says nothing about the token. */
const dots = '••••••••••••';

/** The token with which apps and scripts use the account. Everything here acts at once, and not with "Save". */
export function TokenPart({ hadToken }: { hadToken: boolean }) {
  const { text } = useLanguage();
  const [hasToken, setHasToken] = useState(hadToken);
  /** Only while somebody looks at it. */
  const [shown, setShown] = useState<string>();
  const [isCopied, setCopied] = useState(false);
  const [isAsking, setAsking] = useState(false);
  const show = useMutation({
    mutationFn: readToken,
    // Somebody can have removed it.
    onSuccess: (token) => (token ? setShown(token) : setHasToken(false)),
    gcTime: 0,
  });
  const copy = useMutation({
    mutationFn: async () => {
      if (shown) return copyLater(Promise.resolve(shown));
      const token = readToken().then((found) => {
        if (!found) throw new Error('There is no token');
        return found;
      });
      return copyLater(token);
    },
    onSuccess: () => setCopied(true),
    gcTime: 0,
  });
  const renew = useMutation({
    mutationKey: ['profile-change'],
    mutationFn: renewToken,
    onSuccess: (token) => {
      setHasToken(true);
      setCopied(false);
      setShown((before) => before && token);
    },
    onSettled: () => setAsking(false),
    gcTime: 0,
  });
  const place = useFocusOnStep(`${hasToken} ${isAsking} ${renew.isSuccess}`);
  const isBusy = show.isPending || copy.isPending || renew.isPending;
  const failure = show.error ?? renew.error;
  const ask = () => {
    renew.reset();
    // Another app may have created a token since the dialog opened.
    setAsking(true);
  };
  return (
    <section ref={place} tabIndex={-1} className={styles.part} aria-label={text('token')}>
      <h3>{text('token')}</h3>
      <p className={styles.hint}>{text('token-hint')}</p>
      {hasToken ? (
        <TextInputField
          label={text('token-present')}
          value={shown ?? dots}
          onChange={() => {}}
          isReadOnly
          hint={shown ? undefined : text('token-hidden')}
        />
      ) : (
        <p>{text('token-none')}</p>
      )}
      {isAsking ? (
        <Message
          kind="info"
          actions={
            <>
              <ActionButton isDisabled={isBusy} onPress={() => renew.mutate()}>
                {text('token-renew')}
              </ActionButton>
              <ActionButton isDisabled={isBusy} onPress={() => setAsking(false)}>
                {text('cancel')}
              </ActionButton>
            </>
          }
        >
          {text('token-renew-ask')}
        </Message>
      ) : (
        <div className={styles.buttons}>
          {hasToken && (
            <>
              <ActionButton isDisabled={isBusy} onPress={() => (shown ? setShown(undefined) : show.mutate())}>
                {text(shown ? 'token-hide' : 'token-show')}
              </ActionButton>
              <ActionButton isDisabled={isBusy} onPress={() => copy.mutate()}>
                {text('token-copy')}
              </ActionButton>
            </>
          )}
          <ActionButton isDisabled={isBusy} onPress={ask}>
            {text(hasToken ? 'token-renew' : 'token-create')}
          </ActionButton>
        </div>
      )}
      {isCopied && <Message kind="good">{text('token-copied')}</Message>}
      {copy.error && <Message kind="alarm">{text('token-not-copied')}</Message>}
      {renew.isSuccess && <Message kind="good">{text('token-renewed')}</Message>}
      {failure && <Failure error={failure} />}
    </section>
  );
}

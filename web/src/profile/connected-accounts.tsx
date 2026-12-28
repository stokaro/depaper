import { useIsMutating, useMutation, useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './profile.module.css';
import { disconnect, type Profile, providers } from './requests.ts';
import { useFocusOnStep } from './use-focus-on-step.ts';

/** The server starts a connection on its own sign-in page. */
function localPage(address: string): string | undefined {
  const page = URL.parse(address, document.baseURI);
  return page?.origin === location.origin && !page.pathname.startsWith('//')
    ? page.pathname + page.search
    : undefined;
}

export function ConnectedAccounts({ profile, edited }: { profile: Profile; edited: boolean }) {
  const { text } = useLanguage();
  const [accounts, setAccounts] = useState(profile.social_accounts);
  const [confirm, setConfirm] = useState<number>();
  const place = useFocusOnStep(String(confirm));
  const available = useQuery({ queryKey: ['profile-providers'], queryFn: providers, gcTime: 0 });
  const pending = useIsMutating({ mutationKey: ['profile-change'] });
  const removal = useMutation({
    mutationKey: ['profile-change'],
    mutationFn: disconnect,
    onSuccess: (id) => {
      setAccounts((before) => before.filter((account) => account.id !== id));
      setConfirm(undefined);
    },
  });
  if (available.error) return <Failure error={available.error} onRetry={() => void available.refetch()} />;
  if (!available.data?.length) return null;
  const last = accounts.length === 1 && !profile.has_usable_password;
  const choices = available.data.filter(({ name }) => !accounts.some(({ provider }) => provider === name));
  return (
    <section ref={place} tabIndex={-1} className={styles.part} aria-label={text('profile-links')}>
      <h3>{text('profile-links')}</h3>
      {accounts.map(({ id, provider, name }) => (
        <div className={styles.buttons} key={id}>
          <bdi>{provider}</bdi>
          <bdi>{name}</bdi>
          {confirm === id ? (
            <Message
              kind="info"
              actions={
                <>
                  <ActionButton isDisabled={removal.isPending} onPress={() => removal.mutate(id)}>
                    {text('profile-disconnect')}
                  </ActionButton>
                  <ActionButton isDisabled={removal.isPending} onPress={() => setConfirm(undefined)}>
                    {text('cancel')}
                  </ActionButton>
                </>
              }
            >
              {text('profile-disconnect-ask', { name, provider })}
            </Message>
          ) : (
            <ActionButton
              isDisabled={last || confirm !== undefined}
              onPress={() => {
                removal.reset();
                setConfirm(id);
              }}
            >
              {text('profile-disconnect-from', { provider })}
            </ActionButton>
          )}
        </div>
      ))}
      {last && <p className={styles.hint}>{text('profile-last-link')}</p>}
      {removal.error && <Failure error={removal.error} />}
      {removal.isSuccess && <Message kind="good">{text('profile-disconnected')}</Message>}
      {edited && choices.length > 0 && <p className={styles.hint}>{text('profile-connect-save')}</p>}
      {!edited &&
        !pending &&
        confirm === undefined &&
        choices.map(({ name, login_url }) => {
          const href = localPage(login_url);
          return (
            href && (
              <a key={name} href={href}>
                {text('profile-connect', { provider: name })}
              </a>
            )
          );
        })}
    </section>
  );
}

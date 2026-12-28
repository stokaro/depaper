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
  const passwordsOff = profile.password_sign_in_enabled === false;
  // The account link keeps its provider ID when the display name changes.
  const services = available.data.map(({ name, login_url }) => {
    const href = localPage(login_url);
    const id = href?.match(/\/accounts\/oidc\/([^/]+)\/login\/(?:\?|$)/)?.[1] ?? name;
    return { id, name, href };
  });
  const choices = services.filter(({ id }) => !accounts.some(({ provider }) => provider === id));
  const active = accounts.filter(({ provider }) => services.some(({ id }) => id === provider));
  const remaining = active.length ? active : accounts;
  const needsLink = passwordsOff || !profile.has_usable_password;
  const protectedId = needsLink && remaining.length === 1 ? remaining[0]?.id : undefined;
  return (
    <section ref={place} tabIndex={-1} className={styles.part} aria-label={text('profile-links')}>
      <h3>{text('profile-links')}</h3>
      {accounts.map(({ id, provider: key, name }) => {
        const provider = services.find((service) => service.id === key)?.name ?? key;
        return (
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
                isDisabled={id === protectedId || confirm !== undefined}
                onPress={() => {
                  removal.reset();
                  setConfirm(id);
                }}
              >
                {text('profile-disconnect-from', { provider })}
              </ActionButton>
            )}
          </div>
        );
      })}
      {protectedId !== undefined && (
        <p className={styles.hint}>{text(passwordsOff ? 'profile-passwords-off' : 'profile-last-link')}</p>
      )}
      {removal.error && <Failure error={removal.error} />}
      {removal.isSuccess && <Message kind="good">{text('profile-disconnected')}</Message>}
      {edited && choices.length > 0 && <p className={styles.hint}>{text('profile-connect-save')}</p>}
      {!edited &&
        !pending &&
        confirm === undefined &&
        choices.map(({ id, name, href }) => {
          return (
            href && (
              <a key={id} href={href}>
                {text('profile-connect', { provider: name })}
              </a>
            )
          );
        })}
    </section>
  );
}

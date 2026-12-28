import { useMutation } from '@tanstack/react-query';
import { useRef } from 'react';
import { FileTrigger } from 'react-aria-components';
import { configurationHelp } from '../address.ts';
import { RequestError } from '../api/failure.ts';
import { ActionButton } from '../parts/button.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { Group } from '../settings/fields.tsx';
import { useAppearance } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './configuration.module.css';
import { saveLogo } from './requests.ts';
import { stateOf } from './state.ts';
import { useForm } from './use-configuration-form.ts';

const types = ['image/jpeg', 'image/png', 'image/gif', 'image/svg+xml'];

/**
 * The logo of the installation. A file goes to the server at once, and not with the button "Save". The server
 * draws an SVG file itself. A file that a variable names can still be one, so it is only ever shown as a picture:
 * a browser runs no script of it then.
 */
export function Logo() {
  const { text } = useLanguage();
  const { stored, takeLogo, isReadOnly } = useForm();
  const { logo } = useAppearance();
  const save = useMutation({ mutationFn: saveLogo, onSuccess: takeLogo });
  const place = useRef<HTMLDivElement>(null);
  if (!stored) return null;
  const { variable, from, isSetOutside, isWrongOutside } = stateOf(stored, 'app_logo');
  const isSaved = stored.app_logo !== null;
  const { error, variables: sent } = save;
  const reason = error instanceof RequestError ? error.reasons.app_logo : undefined;
  return (
    <Group title={text('config-logo')}>
      <div ref={place} className={styles.logo}>
        {logo ? <img src={logo} alt={text('config-logo-present')} /> : <p>{text('config-logo-none')}</p>}
        {from === 'outside' && logo && <p>{text('config-logo-outside', { variable })}</p>}
        {from === 'here' && isSetOutside && <p>{text('config-wins', { variable })}</p>}
        {isWrongOutside && <p>{text('config-outside-wrong', { variable })}</p>}
        <p>{text('config-logo-hint')}</p>
        <a href={configurationHelp('app_logo')} target="_blank" rel="noreferrer" className={styles.variable}>
          <bdi>{variable}</bdi>
        </a>
        {!isReadOnly && (
          <div className={styles.buttons}>
            <FileTrigger
              acceptedFileTypes={types}
              onSelect={(files) => {
                const file = files?.[0];
                if (file && !save.isPending) save.mutate(file);
              }}
            >
              <ActionButton isDisabled={save.isPending}>
                {text(save.isPending && sent ? 'config-logo-sending' : 'config-logo-choose')}
              </ActionButton>
            </FileTrigger>
            {isSaved && (
              <ActionButton
                isDisabled={save.isPending}
                onPress={() => {
                  save.mutate(null);
                  // This button goes away with the logo.
                  place.current?.querySelector<HTMLElement>('button')?.focus();
                }}
              >
                {text('config-logo-remove')}
              </ActionButton>
            )}
          </div>
        )}
        <p role="status">{save.isSuccess && text(sent ? 'config-logo-saved' : 'config-logo-removed')}</p>
        {reason && <Message kind="alarm">{text('config-logo-refused', { reason })}</Message>}
        {error && !reason && <Failure error={error} />}
      </div>
    </Group>
  );
}

import { useMutation } from '@tanstack/react-query';
import { type FormEvent, useState } from 'react';
import { Input, Label, TextField } from 'react-aria-components';
import { RequestError } from '../api/client.ts';
import { ActionButton } from '../parts/button.tsx';
import { CopyButton } from '../parts/copy-button.tsx';
import fields from '../parts/fields.module.css';
import { Notes } from '../parts/fields.tsx';
import { LabelText } from '../parts/label-text.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './profile.module.css';
import { type NewApp, newApp, readProfile, turnOff, turnOn } from './requests.ts';
import { useFocusOnStep } from './use-focus-on-step.ts';

type Step =
  | { name: 'off' }
  | { name: 'setup'; app: NewApp }
  /** The server has turned it on, and nobody can read these again. */
  | { name: 'codes'; codes: string[] }
  | { name: 'check' }
  /** The answer with the codes got lost. */
  | { name: 'lost' }
  | { name: 'on' };

/** In groups, a person can type it into an app without a mistake. */
const inGroups = (secret: string): string => secret.replace(/(.{4})(?=.)/g, '$1 ');

/** A code from an app after the password. Everything here acts at once, and not with "Save". */
export function FactorPart({ isOn }: { isOn: boolean }) {
  const { text } = useLanguage();
  const [step, setStep] = useState<Step>(isOn ? { name: 'on' } : { name: 'off' });
  const [code, setCode] = useState('');
  const [isAsking, setAsking] = useState(false);
  const [isWrong, setWrong] = useState(false);
  const begin = useMutation({
    mutationFn: newApp,
    onSuccess: (app) => {
      setCode('');
      setWrong(false);
      setStep({ name: 'setup', app });
    },
    gcTime: 0,
  });
  // If the reply is lost, only repeat the read. The change can already have taken effect.
  const check = useMutation({
    mutationFn: readProfile,
    onSuccess: (profile) => setStep(profile.is_mfa_enabled ? { name: 'lost' } : { name: 'off' }),
    gcTime: 0,
  });
  const finish = useMutation({
    mutationKey: ['profile-change'],
    mutationFn: async (secret: string) => {
      try {
        return await turnOn(secret, code.replace(/\s/g, ''));
      } catch (error) {
        // The codes come only once, so nobody may think that it is off.
        if (error instanceof RequestError && error.kind !== 'away') throw error;
        return 'check';
      }
    },
    onSuccess: (codes) => {
      if (codes === 'check') {
        setStep({ name: 'check' });
        check.mutate();
      } else if (codes) setStep({ name: 'codes', codes });
      else setWrong(true);
    },
    gcTime: 0,
  });
  const end = useMutation({
    mutationKey: ['profile-change'],
    mutationFn: turnOff,
    onSuccess: () => {
      setAsking(false);
      setStep({ name: 'off' });
    },
  });
  const place = useFocusOnStep(`${step.name} ${isAsking}`);
  const error = begin.error ?? finish.error ?? end.error;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (step.name === 'setup' && code.trim() && !finish.isPending) finish.mutate(step.app.secret);
  };
  return (
    <section ref={place} tabIndex={-1} className={styles.part} aria-label={text('factor')}>
      <h3>{text('factor')}</h3>
      <p className={styles.hint}>{text('factor-hint')}</p>
      {step.name === 'off' && (
        <>
          <p>{text('factor-is-off')}</p>
          <div className={styles.buttons}>
            <ActionButton isDisabled={begin.isPending} onPress={() => begin.mutate()}>
              {text('factor-begin')}
            </ActionButton>
          </div>
        </>
      )}
      {step.name === 'setup' && (
        <form className={styles.part} onSubmit={submit} noValidate>
          <p>{text('factor-scan')}</p>
          <img
            className={styles.picture}
            alt={text('factor-picture')}
            src={`data:image/svg+xml,${encodeURIComponent(step.app.qr_svg)}`}
          />
          <p>{text('factor-by-hand')}</p>
          <div className={styles.secret}>
            <code translate="no">{inGroups(step.app.secret)}</code>
            <CopyButton value={step.app.secret} name={text('factor-secret')} />
          </div>
          <TextField
            className={fields.field}
            value={code}
            onChange={(next) => {
              setCode(next);
              setWrong(false);
            }}
            isInvalid={isWrong}
            inputMode="numeric"
          >
            <Label className={fields.label}>
              <LabelText>{text('factor-code')}</LabelText>
            </Label>
            <Input className={`${fields.input} ${fields.number}`} autoComplete="one-time-code" dir="ltr" />
            <Notes
              hint={text('factor-code-hint')}
              error={isWrong && <span role="status">{text('factor-wrong-code')}</span>}
            />
          </TextField>
          <div className={styles.buttons}>
            <ActionButton type="submit" isDisabled={!code.trim() || finish.isPending}>
              {text('factor-turn-on')}
            </ActionButton>
            <ActionButton isDisabled={finish.isPending} onPress={() => setStep({ name: 'off' })}>
              {text('cancel')}
            </ActionButton>
          </div>
        </form>
      )}
      {step.name === 'check' &&
        (check.error ? <Failure error={check.error} onRetry={() => check.mutate()} /> : <Loading />)}
      {step.name === 'codes' && (
        <>
          <Message kind="good">{text('factor-codes-only-now')}</Message>
          <p>{text('factor-codes-help')}</p>
          <ul className={styles.codes} translate="no" aria-label={text('factor-codes')}>
            {step.codes.map((one) => (
              <li key={one}>{one}</li>
            ))}
          </ul>
          <div className={styles.buttons}>
            <CopyButton value={step.codes.join('\n')} name={text('factor-codes')} />
            <ActionButton onPress={() => setStep({ name: 'on' })}>{text('factor-codes-done')}</ActionButton>
          </div>
        </>
      )}
      {(step.name === 'on' || step.name === 'lost') && (
        <>
          {step.name === 'lost' ? (
            <Message kind="alarm">{text('factor-codes-lost')}</Message>
          ) : (
            <p>{text('factor-is-on')}</p>
          )}
          {isAsking ? (
            <Message
              kind="info"
              actions={
                <>
                  <ActionButton isDisabled={end.isPending} onPress={() => end.mutate()}>
                    {text('factor-turn-off')}
                  </ActionButton>
                  <ActionButton isDisabled={end.isPending} onPress={() => setAsking(false)}>
                    {text('cancel')}
                  </ActionButton>
                </>
              }
            >
              {text('factor-turn-off-ask')}
            </Message>
          ) : (
            <div className={styles.buttons}>
              <ActionButton onPress={() => setAsking(true)}>{text('factor-turn-off')}</ActionButton>
            </div>
          )}
        </>
      )}
      {error && <Failure error={error} />}
    </section>
  );
}

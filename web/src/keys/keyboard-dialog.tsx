import { useEffect, useEffectEvent } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './keyboard-dialog.module.css';
import { isSingle, type Key, keyOf } from './registry.ts';
import { isMac, registry } from './use-keys.ts';

/** These come from the browser and from the controls themselves. */
const ordinary: { sign: MessageId; meaning: MessageId }[] = [
  { sign: 'key-tab', meaning: 'key-tab-meaning' },
  { sign: 'key-enter', meaning: 'key-enter-meaning' },
  { sign: 'key-space', meaning: 'key-space-meaning' },
  { sign: 'key-arrows', meaning: 'key-arrows-meaning' },
  { sign: 'key-escape', meaning: 'key-escape-meaning' },
  { sign: 'key-f6', meaning: 'key-f6-meaning' },
];

function Signs({ of }: { of: Key }) {
  const { text, direction } = useLanguage();
  const forward = direction === 'rtl' ? '←' : '→';
  const signs: Record<string, string> = {
    Mod: isMac ? '⌘' : text('key-ctrl'),
    Shift: isMac ? '⇧' : text('key-shift'),
    Escape: text('key-escape'),
    Enter: text('key-enter'),
    Forward: forward,
    Back: forward === '→' ? '←' : '→',
  };
  return of.split('+').map((part) => <kbd key={part}>{signs[part] ?? part.toUpperCase()}</kbd>);
}

function KeyList({ onClose }: { onClose: () => void }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
  const hasSingles = usePreference('depaper.single_keys');
  const groups = registry
    .list()
    .map(({ name, actions }) => ({
      name,
      actions: actions.filter(({ key }) => hasSingles || !isSingle(key)),
    }))
    .filter(({ actions }) => actions.length);
  // The key that has opened the list closes it too.
  const press = useEffectEvent((event: KeyboardEvent) => {
    if (hasSingles && !event.repeat && keyOf(event, { isMac, isMirrored: false }) === '?') onClose();
  });
  useEffect(() => {
    const listen = (event: KeyboardEvent) => press(event);
    window.addEventListener('keydown', listen);
    return () => window.removeEventListener('keydown', listen);
  }, []);
  return (
    <>
      {groups.map(({ name, actions }) => (
        <section key={name} className={styles.group}>
          <h3>{name}</h3>
          <dl className={styles.keys}>
            {actions.map(({ key, meaning }) => (
              <div key={key}>
                <dt>
                  <Signs of={key} />
                </dt>
                <dd>{meaning}</dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
      <section className={styles.group}>
        <h3>{text('keys-ordinary')}</h3>
        <dl className={styles.keys}>
          {ordinary.map(({ sign, meaning }) => (
            <div key={sign}>
              <dt>
                <kbd>{text(sign as 'key-tab')}</kbd>
              </dt>
              <dd>{text(meaning as 'key-tab-meaning')}</dd>
            </div>
          ))}
        </dl>
      </section>
      <CheckField
        label={text('single-keys')}
        hint={text('single-keys-hint')}
        value={hasSingles}
        onChange={(isOn) => save({ 'depaper.single_keys': isOn })}
      />
    </>
  );
}

/** All keys that work on the present page. */
export function KeyboardDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  return (
    <Dialog
      title={text('keyboard')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <ActionButton main onPress={onClose}>
          {text('close')}
        </ActionButton>
      }
    >
      <KeyList onClose={onClose} />
    </Dialog>
  );
}

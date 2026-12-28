import {
  type Ref,
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { Button, Input, type InputProps } from 'react-aria-components';
import { flushSync } from 'react-dom';
import { useLanguage } from '../text/language.tsx';
import styles from './fields.module.css';
import { PreviewIcon } from './icons.tsx';

export interface SecretOptions {
  showLabel?: string | undefined;
  /** A form that sends entries without a submit event can hide the password first. */
  hide?: Ref<() => void> | undefined;
}

/**
 * The input for a password, with a button that shows what the user has typed. It belongs into a `TextField` with
 * the type "password". It is apart from the other fields, because the viewer needs only this one.
 */
export function SecretInput({
  hasNothingToShow = false,
  showLabel,
  hide,
  ...props
}: Pick<InputProps, 'autoComplete' | 'placeholder'> &
  SecretOptions & {
    /** The dots stand for a password of the server, and nobody can read that one. */
    hasNothingToShow?: boolean;
  }) {
  const { text } = useLanguage();
  const input = useRef<HTMLInputElement>(null);
  const [isShown, setShown] = useState(false);
  if (isShown && hasNothingToShow) setShown(false);
  const mask = useCallback(() => flushSync(() => setShown(false)), []);
  useImperativeHandle(hide, () => mask, [mask]);
  const cursor = useRef<[number | null, number | null]>(undefined);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the browser moves the cursor when the type changes
  useLayoutEffect(() => {
    if (cursor.current && document.activeElement === input.current)
      input.current?.setSelectionRange(...cursor.current);
    cursor.current = undefined;
  }, [isShown]);
  // A browser can keep what stands in a usual field when the form goes to the server.
  useEffect(() => {
    const form = input.current?.form;
    form?.addEventListener('submit', mask, true);
    return () => form?.removeEventListener('submit', mask, true);
  }, [mask]);
  return (
    <div className={styles.input}>
      <Input
        {...props}
        ref={input}
        className={styles.secret}
        type={isShown ? 'text' : 'password'}
        // Some browsers send a usual text to a server that checks the spelling.
        spellCheck="false"
        autoCapitalize="none"
        autoCorrect="off"
      />
      {!hasNothingToShow && (
        <Button
          className={styles.inner}
          aria-label={showLabel ?? text('secret-show')}
          aria-pressed={isShown}
          // The cursor stays in the field, and a phone keeps its keyboard.
          preventFocusOnPress
          onPress={() => {
            const { selectionStart = null, selectionEnd = null } = input.current ?? {};
            cursor.current = [selectionStart, selectionEnd];
            setShown(!isShown);
          }}
        >
          <PreviewIcon />
        </Button>
      )}
    </div>
  );
}

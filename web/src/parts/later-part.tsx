import { type ComponentType, type ReactNode, useEffect, useRef, useState } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import styles from './later-part.module.css';
import { Loading } from './loading.tsx';
import { hasMouse } from './media.ts';
import { Message } from './message.tsx';

interface OwnProps<Props> {
  /** A function outside of the component that imports the part. */
  load: () => Promise<ComponentType<Props>>;
  /** What stands here until the script is there. */
  waiting?: ReactNode;
  /** The class of the box around the message, for a part that fills an area. */
  failedClass?: string | undefined;
  /** The name of the field that is missing. */
  failedLabel?: string | undefined;
}

/** What has arrived already. It stands on the page at once the next time. */
const arrived = new WeakMap<object, unknown>();

const controls = 'input, textarea, select, button, a[href], [tabindex="0"]';

/** The first control behind this place that takes the focus. A field of React Aria can begin with a template. */
function nextControl(place: Element): HTMLElement | undefined {
  for (let next = place.nextElementSibling; next; next = next.nextElementSibling) {
    const found = [...next.querySelectorAll<HTMLElement>(controls)].find(
      (one) => one.checkVisibility() && !one.matches(':disabled, [aria-disabled="true"]'),
    );
    if (found) return found;
  }
  return undefined;
}

/**
 * A part of a page that the browser loads when it is needed, so that the interface starts quickly. Use this
 * in place of `lazy` of React. There, a script that does not load takes everything away up to the next error
 * boundary, with the entries of the user, and it can never be loaded again. Here, a message stands in the place
 * of the part alone, with a button for the next try. `LaterDialog` is the same for a dialog.
 */
export function LaterPart<Props extends object>({
  load,
  waiting = <Loading />,
  failedClass,
  failedLabel,
  ...props
}: Props & OwnProps<Props>) {
  const { text } = useLanguage();
  const [Loaded, setLoaded] = useState(() => arrived.get(load) as ComponentType<Props> | undefined);
  /** The message stays during the next try, and its button keeps the focus. */
  const [state, setState] = useState<'first' | 'failed' | 'again'>('first');
  const message = useRef<HTMLDivElement>(null);
  const start = useRef<HTMLSpanElement>(null);
  const [takesFocus, setTakesFocus] = useState(false);
  const isMissing = !Loaded && state !== 'failed';
  useEffect(() => {
    if (!isMissing) return;
    let isWanted = true;
    load().then(
      (part) => {
        arrived.set(load, part);
        if (!isWanted) return;
        // The user can have gone on to another field.
        setTakesFocus(message.current?.contains(document.activeElement) === true);
        setLoaded(() => part);
      },
      () => isWanted && setState('failed'),
    );
    return () => {
      isWanted = false;
    };
  }, [isMissing, load]);
  useEffect(() => {
    const place = start.current;
    // A calendar has taken the focus itself.
    if (!takesFocus || !place || document.activeElement !== document.body) return;
    // On a phone, a text field would open the keyboard. There, and for a part that has no control yet, the focus
    // stays right before the part.
    ((hasMouse() ? nextControl(place) : undefined) ?? place).focus();
  }, [takesFocus]);
  if (Loaded) {
    return (
      <>
        {takesFocus && <span ref={start} tabIndex={-1} className={styles.start} />}
        <Loaded {...(props as unknown as Props)} />
      </>
    );
  }
  if (state === 'first') return waiting;
  return (
    <div ref={message} className={failedClass}>
      <Message
        kind="alarm"
        actions={
          <ActionButton isDisabled={state === 'again'} onPress={() => setState('again')}>
            {text('try-again')}
          </ActionButton>
        }
      >
        {failedLabel && (
          <p>
            <bdi>{failedLabel}</bdi>
          </p>
        )}
        <p>{text(state === 'again' ? 'loading' : 'part-failed')}</p>
      </Message>
    </div>
  );
}

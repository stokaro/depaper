import { type ComponentType, type ReactNode, useEffect, useState } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Loading } from './loading.tsx';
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
  const [isFailed, setFailed] = useState(false);
  const isMissing = !Loaded && !isFailed;
  useEffect(() => {
    if (!isMissing) return;
    let isWanted = true;
    load().then(
      (part) => {
        arrived.set(load, part);
        if (isWanted) setLoaded(() => part);
      },
      () => isWanted && setFailed(true),
    );
    return () => {
      isWanted = false;
    };
  }, [isMissing, load]);
  if (Loaded) return <Loaded {...(props as unknown as Props)} />;
  if (!isFailed) return waiting;
  return (
    <div className={failedClass}>
      <Message
        kind="alarm"
        actions={<ActionButton onPress={() => setFailed(false)}>{text('try-again')}</ActionButton>}
      >
        {failedLabel && (
          <p>
            <bdi>{failedLabel}</bdi>
          </p>
        )}
        <p>{text('part-failed')}</p>
      </Message>
    </div>
  );
}

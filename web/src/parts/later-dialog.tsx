import { type ComponentType, useEffect, useEffectEvent, useState } from 'react';
import { notify } from '../notices/store.ts';
import { useLanguage } from '../text/language.tsx';

interface OpenProps {
  isOpen: boolean;
  onClose: () => void;
}

/**
 * A dialog that the browser loads when somebody opens it, so that the interface starts quickly. If the server
 * is away, a message says so, and the next try loads again.
 */
export function LaterDialog<Props extends OpenProps>({
  load,
  ...props
}: Props & {
  /** A function outside of the component that imports the dialog. */
  load: () => Promise<ComponentType<Props>>;
}) {
  const { isOpen, onClose } = props;
  const { text } = useLanguage();
  const [Loaded, setLoaded] = useState<ComponentType<Props>>();
  const fail = useEffectEvent(() => {
    notify({ kind: 'alarm', text: text('dialog-failed') });
    onClose();
  });
  const isMissing = isOpen && !Loaded;
  useEffect(() => {
    if (!isMissing) return;
    let isWanted = true;
    load().then(
      (dialog) => isWanted && setLoaded(() => dialog),
      () => isWanted && fail(),
    );
    return () => {
      isWanted = false;
    };
  }, [isMissing, load]);
  return Loaded ? <Loaded {...(props as unknown as Props)} /> : null;
}

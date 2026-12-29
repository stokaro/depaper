import { useContext } from 'react';
import { Button, Focusable } from 'react-aria-components';
import { Hint } from '../parts/hint.tsx';
import { CrossIcon, InfoIcon, LinkIcon } from '../parts/start-icons.tsx';
import { useLanguage } from '../text/language.tsx';
import { ShowGuide } from './guide.ts';
import styles from './version.module.css';
import { releasePage, useVersion } from './version.tsx';

const load = async () => (await import('./about.tsx')).About;

/** On phones the check runs even while the navigation is closed. */
export function VersionButton({ narrow = false, checkOnly }: { narrow?: boolean; checkOnly?: boolean }) {
  const guide = useContext(ShowGuide);
  const { text } = useLanguage();
  const { build, update, dismiss } = useVersion();
  if (!build || checkOnly) return null;
  const show = () => {
    dismiss?.();
    guide({ load });
  };
  const name = text('version', { version: build });
  const available = update && text('release-available', { version: update });
  return (
    <div className={styles.version} data-narrow={narrow || undefined}>
      <Hint text={name} placement="end" isOff={!narrow}>
        <Button className={styles.open} aria-label={name} onPress={show}>
          {narrow ? <InfoIcon /> : name}
        </Button>
      </Hint>
      {dismiss && (
        <Button className={styles.badge} aria-label={text('release-dismiss')} onPress={dismiss}>
          {!narrow && text('release-new')}
          <CrossIcon />
        </Button>
      )}
      {update && available && (
        <Hint text={available} placement="end" isOff={!narrow}>
          <Focusable>
            <a href={releasePage(update)} aria-label={available} target="_blank" rel="noopener noreferrer">
              {narrow ? <LinkIcon /> : available}
            </a>
          </Focusable>
        </Hint>
      )}
    </div>
  );
}

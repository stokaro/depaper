import { Button } from 'react-aria-components';
import { Hint } from '../parts/hint.tsx';
import { CrossIcon, InfoIcon } from '../parts/start-icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './version.module.css';
import { releasePage, useVersion } from './version.tsx';

export function VersionButton({ narrow, onAbout }: { narrow: boolean; onAbout: () => void }) {
  const { text } = useLanguage();
  const { build, update, dismiss } = useVersion();
  if (!build) return null;
  const show = () => {
    dismiss?.();
    onAbout();
  };
  const name = text('version', { version: build });
  return (
    <div className={styles.version}>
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
      {update && (
        <a href={releasePage(update)} target="_blank" rel="noopener noreferrer">
          {text('release-available', { version: update })}
        </a>
      )}
    </div>
  );
}

import { Button } from 'react-aria-components';
import { notify } from '../notices/store.ts';
import { useLanguage } from '../text/language.tsx';
import { copyText } from './copy.ts';
import styles from './copy-id.module.css';
import { CopyIcon } from './icons.tsx';

/** Shows the ID of the object that the page is about, and copies it for a script or a support request. */
export function CopyId({ id }: { id: number }) {
  const { text } = useLanguage();
  const copy = async () => {
    try {
      await copyText(String(id));
      notify({ kind: 'good', text: text('id-copied', { id: String(id) }) });
    } catch {
      notify({ kind: 'alarm', text: text('id-not-copied', { id: String(id) }) });
    }
  };
  return (
    <Button className={styles.id} aria-label={text('copy-id', { id: String(id) })} onPress={copy}>
      {text('object-id', { id: String(id) })}
      <CopyIcon />
    </Button>
  );
}

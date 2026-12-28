import { notify } from '../notices/store.ts';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import { copyText } from './copy.ts';
import { CopyIcon } from './start-icons.tsx';

/** Copies a value that stands beside it. `name` says what it is. */
export function CopyButton({ value, name }: { value: string; name: string }) {
  const { text } = useLanguage();
  const copy = async () => {
    try {
      await copyText(value);
      notify({ kind: 'good', text: text('value-copied', { name }) });
    } catch {
      notify({ kind: 'alarm', text: text('value-not-copied', { name }) });
    }
  };
  return <IconButton label={text('copy-value', { name })} icon={<CopyIcon />} onPress={copy} />;
}

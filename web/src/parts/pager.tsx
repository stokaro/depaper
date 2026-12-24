import { useState } from 'react';
import { Input, TextField } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { IconButton } from './button.tsx';
import { BackIcon, ForwardIcon } from './icons.tsx';
import styles from './pager.module.css';

/** The number of the page can be typed. It counts when the user leaves the field or presses Enter. */
export function Pager({
  page,
  pages,
  onPage,
  isAtEnd = false,
}: {
  /** The list has the control twice, and each needs its own name. */
  isAtEnd?: boolean;
  page: number;
  pages: number;
  onPage: (page: number) => void;
}) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState<string>();
  if (pages < 2) return null;
  const go = () => {
    const wanted = Math.min(Math.max(Number(typed), 1), pages);
    setTyped(undefined);
    if (typed && wanted !== page) onPage(wanted);
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form
    <div
      role="group"
      aria-label={text(isAtEnd ? 'pages-of-list-end' : 'pages-of-list')}
      className={styles.pager}
    >
      <IconButton
        label={text('previous-page')}
        icon={<BackIcon />}
        isDisabled={page <= 1}
        onPress={() => onPage(page - 1)}
      />
      <TextField
        aria-label={text('page')}
        inputMode="numeric"
        value={typed ?? String(page)}
        onChange={(value) => setTyped(value.replace(/\D/g, '').slice(0, 9))}
        onBlur={go}
        onKeyDown={({ key }) => key === 'Enter' && go()}
      >
        <Input className={styles.page} style={{ inlineSize: `${String(pages).length + 2}ch` }} />
      </TextField>
      <span>{text('page-of', { count: pages })}</span>
      <IconButton
        label={text('next-page')}
        icon={<ForwardIcon />}
        isDisabled={page >= pages}
        onPress={() => onPage(page + 1)}
      />
    </div>
  );
}

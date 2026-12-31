import { type ReactNode, type Ref, useState } from 'react';
import { Link } from 'react-router';
import { IconButton } from '../parts/button.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { MenuIcon } from '../parts/start-icons.tsx';
import { useAppearance, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { Bell } from './bell.tsx';
import { GlobalSearch } from './global-search.tsx';
import styles from './top-bar.module.css';
import { UserMenu } from './user-menu.tsx';

const loadAsk = async () => (await import('../chat/ask-button.tsx')).AskButton;

/** The mark of Depaper: a sheet in a folder, the same as in icon.svg. */
const Mark = () => (
  <svg className={styles.mark} viewBox="0 0 32 32" width="24" height="24" aria-hidden="true">
    <path className={styles.folder} d="M4 9h24v17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z" />
    <path className={styles.tab} d="M7 4h8a2 2 0 0 1 2 2v5H5V6a2 2 0 0 1 2-2z" />
    <path className={styles.lines} d="M9 14h14v2H9zm0 5h9v2H9z" />
  </svg>
);

/**
 * The way to the dashboard. An own logo or title takes the place of the mark
 * and the name, and a small note names the product.
 */
function Brand() {
  const { text } = useLanguage();
  const { title, logo } = useAppearance();
  const [brokenLogo, setBrokenLogo] = useState<string>();
  const hasLogo = logo !== undefined && logo !== brokenLogo;
  return (
    <Link
      to="/dashboard"
      className={styles.brand}
      aria-label={text('to-dashboard', { archive: title ?? 'Depaper' })}
    >
      {hasLogo ? (
        <img className={styles.logo} src={logo} alt="" onError={() => setBrokenLogo(logo)} />
      ) : (
        <Mark />
      )}
      <span className={styles.names} translate="no">
        {(title || !hasLogo) && <span className={styles.title}>{title ?? 'Depaper'}</span>}
        {(title || hasLogo) && <span className={styles.product}>{'Depaper'}</span>}
      </span>
    </Link>
  );
}

/** The bar above every page. `actions` are the controls that work on every page. */
export function TopBar({
  focusSearch,
  onMenu,
  onKeyboard,
  actions,
}: {
  focusSearch: Ref<() => void>;
  onMenu?: (() => void) | undefined;
  onKeyboard: () => void;
  actions?: ReactNode;
}) {
  const { text } = useLanguage();
  const { settings } = useMyself();
  return (
    <header className={styles.bar}>
      {onMenu && (
        <IconButton id="menu-button" label={text('open-navigation')} icon={<MenuIcon />} onPress={onMenu} />
      )}
      <Brand />
      <GlobalSearch focusSearch={focusSearch} />
      <div className={styles.actions}>
        {actions}
        {settings.ai_chat_enabled === true && <LaterPart load={loadAsk} waiting={null} />}
        <Bell />
        <UserMenu onKeyboard={onKeyboard} />
      </div>
    </header>
  );
}

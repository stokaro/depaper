import { useSyncExternalStore } from 'react';
import { Focusable } from 'react-aria-components';
import { NavLink } from 'react-router';
import styles from '../../frame/navigation.module.css';
import { IconButton } from '../../parts/button.tsx';
import { useFocusStays } from '../../parts/focus.ts';
import { Hint } from '../../parts/hint.tsx';
import { CrossIcon, FileIcon } from '../../parts/icons.tsx';
import { useLanguage } from '../../text/language.tsx';
import { askToClose, openDocuments, subscribeToOpen } from './kept.ts';
import own from './list-part.module.css';

/** The open documents in the navigation, the newest at the top. */
export function OpenDocumentsList({ narrow }: { narrow: boolean }) {
  const { text } = useLanguage();
  const documents = useSyncExternalStore(subscribeToOpen, openDocuments);
  const stays = useFocusStays('a, button');
  const heading = text('open-list');
  return (
    <section {...stays} className={styles.group} aria-label={heading}>
      <div className={own.heading}>
        <h2 className={narrow ? styles.unseen : styles.heading}>{heading}</h2>
        {!narrow && documents.length > 1 && (
          <IconButton label={text('open-close-all')} icon={<CrossIcon />} onPress={() => askToClose('all')} />
        )}
      </div>
      <ul>
        {documents.map(({ id, title, list, entries }) => {
          const name = title || text('untitled', { id: String(id) });
          const words = entries ? text('open-unsaved', { title: name }) : name;
          return (
            <li key={id} className={own.entry}>
              <Hint text={words} placement="end" isOff={!narrow}>
                <Focusable>
                  <NavLink
                    to={`/documents/${id}/details`}
                    state={{ list }}
                    aria-label={words}
                    className={`${styles.entry} ${own.link}`}
                  >
                    <FileIcon />
                    <span className={narrow ? styles.unseen : styles.label} dir="auto">
                      {name}
                    </span>
                    {entries && <span className={own.mark} aria-hidden="true" />}
                  </NavLink>
                </Focusable>
              </Hint>
              {!narrow && (
                <IconButton
                  label={text('open-close', { title: name })}
                  icon={<CrossIcon />}
                  onPress={() => askToClose({ ids: [id] })}
                />
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

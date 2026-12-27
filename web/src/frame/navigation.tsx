import { Fragment, type ReactNode, useId } from 'react';
import { Button, Focusable } from 'react-aria-components';
import { NavLink } from 'react-router';
import { documentation } from '../address.ts';
import { useListAddress } from '../documents/display.ts';
import {
  documentationIcon as DocumentationIcon,
  isOpen,
  type MainPage,
  type Page,
  pages,
} from '../pages/table.ts';
import { Hint } from '../parts/hint.tsx';
import { DownIcon, EditIcon, NarrowIcon } from '../parts/icons.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { useShownViews } from '../views/shown-views.ts';
import { ViewPicture } from '../views/view-picture.tsx';
import styles from './navigation.module.css';

interface EntryProps {
  page: Page & { icon?: MainPage['icon'] };
  address: string;
  narrow: boolean;
  /** The entry is not marked while one of its parts is the current page. */
  end?: boolean;
}

function Entry({ page, address, narrow, end = false }: EntryProps) {
  const { text } = useLanguage();
  const name = text(page.name);
  const Icon = page.icon;
  return (
    <Hint text={name} placement="end" isOff={!narrow}>
      <Focusable>
        <NavLink to={address} end={end} className={styles.entry ?? ''}>
          {Icon && <Icon />}
          <span className={narrow ? styles.unseen : styles.label}>{name}</span>
          {page.planned && <span className={narrow ? styles.unseen : styles.planned}>{text('planned')}</span>}
        </NavLink>
      </Focusable>
    </Hint>
  );
}

/** The pages below another page. The user can fold them. */
function Parts({ page, narrow }: { page: MainPage; narrow: boolean }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const save = useSaveOnTheSide();
  const id = useId();
  const isFolded = usePreference('attributes_sections_collapsed').includes('attributes');
  const parts = (page.parts ?? []).filter((part) => isOpen(part, myself));
  const name = text(page.name);
  return (
    <>
      <div className={styles.parent}>
        <Entry page={page} address={`/${page.path}`} narrow={narrow} end={!isFolded && !narrow} />
        {!narrow && (
          <Button
            className={styles.fold}
            aria-expanded={!isFolded}
            aria-controls={id}
            aria-label={text('show-parts', { page: name })}
            onPress={() => save({ attributes_sections_collapsed: isFolded ? [] : ['attributes'] })}
          >
            <DownIcon />
          </Button>
        )}
      </div>
      <ul id={id} className={styles.parts} hidden={isFolded || narrow}>
        {parts.map((part) => (
          <li key={part.path}>
            <Entry page={part} address={`/${page.path}/${part.path}`} narrow={false} />
          </li>
        ))}
      </ul>
    </>
  );
}

const groups: { id: MainPage['group']; heading?: MessageId }[] = [
  { id: 'work' },
  { id: 'manage', heading: 'group-manage' },
  { id: 'administer', heading: 'group-administer' },
];

function Group({
  heading,
  narrow,
  children,
}: {
  heading?: string | undefined;
  narrow: boolean;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section className={styles.group} aria-labelledby={heading && id}>
      {heading && (
        <h2 id={id} className={narrow ? styles.unseen : styles.heading}>
          {heading}
        </h2>
      )}
      <ul>{children}</ul>
    </section>
  );
}

/** The saved views that the user has put here. #457 adds their numbers. */
function Views({ narrow }: { narrow: boolean }) {
  const { text } = useLanguage();
  const views = useShownViews('sidebar');
  if (!views.length) return null;
  return (
    <Group heading={text('title-saved-views')} narrow={narrow}>
      {views.map(({ id, name, icon }) => (
        <li key={id}>
          <Hint text={name} placement="end" isOff={!narrow}>
            <Focusable>
              <NavLink to={`/view/${id}`} className={styles.entry ?? ''}>
                <ViewPicture name={icon} />
                <span className={narrow ? styles.unseen : styles.label} dir="auto">
                  {name}
                </span>
              </NavLink>
            </Focusable>
          </Hint>
        </li>
      ))}
    </Group>
  );
}

/** The links to all pages that the user may open. `narrow` shows only their signs. */
export function Navigation({ narrow = false }: { narrow?: boolean }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const hidden = usePreference('sidebar.hidden_items');
  const list = useListAddress();
  const { depaper_version: version } = myself.settings;
  const visible = pages.filter(
    (page) => isOpen(page, myself) && !(page.hides && hidden.includes(page.hides)),
  );
  return (
    <nav aria-label={text('navigation')} className={`${styles.navigation} ${narrow ? styles.narrow : ''}`}>
      {groups.map(({ id, heading }) => {
        const entries = visible.filter(({ group }) => group === id);
        const showsDocumentation = id === 'administer' && !hidden.includes('documentation');
        const views = id === 'work' && <Views narrow={narrow} />;
        if (!entries.length && !showsDocumentation) return views && <Fragment key={id}>{views}</Fragment>;
        return (
          <Fragment key={id}>
            <Group
              heading={heading && entries.length ? text(heading as 'group-manage') : undefined}
              narrow={narrow}
            >
              {entries.map((page) => (
                <li key={page.path}>
                  {page.parts ? (
                    <Parts page={page} narrow={narrow} />
                  ) : (
                    <Entry
                      page={page}
                      address={page.path === 'documents' ? list : `/${page.path}`}
                      narrow={narrow}
                    />
                  )}
                </li>
              ))}
              {showsDocumentation && (
                <li>
                  <Hint text={text('documentation')} placement="end" isOff={!narrow}>
                    <Focusable>
                      <a href={documentation} target="_blank" rel="noreferrer" className={styles.entry}>
                        <DocumentationIcon />
                        <span className={narrow ? styles.unseen : styles.label}>{text('documentation')}</span>
                      </a>
                    </Focusable>
                  </Hint>
                </li>
              )}
            </Group>
            {views}
          </Fragment>
        );
      })}
      {/* #186 adds the link to its release notes. */}
      {!narrow && typeof version === 'string' && (
        <p className={styles.version}>{text('version', { version })}</p>
      )}
    </nav>
  );
}

/** Opens the dialog that hides and sorts the entries. A user whose preferences are not saved has nothing from it. */
export function ArrangeButton({ narrow = false, onPress }: { narrow?: boolean; onPress: () => void }) {
  const { text } = useLanguage();
  const { preferences } = useApp();
  if (!preferences.canSave) return null;
  const label = text('arrange');
  return (
    <Hint text={label} placement="end" isOff={!narrow}>
      <Button className={styles.toggle} aria-label={label} onPress={onPress}>
        <EditIcon />
        {!narrow && label}
      </Button>
    </Hint>
  );
}

/** The navigation at the side of a wide window, with the control that makes it narrow. */
export function Sidebar({ onArrange }: { onArrange: () => void }) {
  const { text } = useLanguage();
  const narrow = usePreference('slim_sidebar');
  const save = useSaveOnTheSide();
  const label = text(narrow ? 'navigation-wide' : 'navigation-narrow');
  return (
    <div className={`${styles.sidebar} ${narrow ? styles.narrow : ''}`}>
      <Navigation narrow={narrow} />
      <div className={styles.controls}>
        <ArrangeButton narrow={narrow} onPress={onArrange} />
        <Hint text={label} placement="end" isOff={!narrow}>
          <Button
            className={styles.toggle}
            aria-label={label}
            onPress={() => save({ slim_sidebar: !narrow })}
          >
            <NarrowIcon />
            {!narrow && label}
          </Button>
        </Hint>
      </div>
    </div>
  );
}

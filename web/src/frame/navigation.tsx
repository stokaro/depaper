import { Fragment, type ReactNode, useId, useSyncExternalStore } from 'react';
import { Button, Focusable } from 'react-aria-components';
import { NavLink } from 'react-router';
import { documentation } from '../address.ts';
import { useListAddress } from '../documents/display.ts';
import { hasOpen, subscribeToOpen } from '../documents/open/kept.ts';
import {
  documentationIcon as DocumentationIcon,
  isOpen,
  type MainPage,
  type Page,
  pages,
} from '../pages/table.ts';
import { Hint } from '../parts/hint.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { DownIcon, EditIcon, NarrowIcon } from '../parts/start-icons.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { useShownViews } from '../views/shown-views.ts';
import { useTasksNumber, useViewNumbers } from '../views/use-numbers.ts';
import { ViewPicture } from '../views/view-picture.tsx';
import styles from './navigation.module.css';

const loadVersion = async () => (await import('./version-button.tsx')).VersionButton;

interface EntryProps {
  page: Page & { icon?: MainPage['icon'] };
  address: string;
  narrow: boolean;
  /** The entry is not marked while one of its parts is the current page. */
  end?: boolean;
  /** How many things there need somebody. */
  attention?: number;
}

/** More than this is only "many" beside a sign. */
const mostInNarrow = 999;

/** A number at the end of an entry, or at its sign in the narrow form. The words are for screen readers. */
function Count({
  count,
  words,
  narrow,
  isMarked = false,
}: {
  count: number;
  words: string;
  narrow: boolean;
  isMarked?: boolean;
}) {
  const { number } = useFormats();
  const shown = narrow && count > mostInNarrow ? `${number(mostInNarrow)}+` : number(count);
  return (
    <>
      <span
        aria-hidden="true"
        className={`${narrow ? styles.badge : styles.count} ${isMarked ? styles.marked : ''}`}
      >
        {shown}
      </span>
      <span className={styles.unseen}>{`, ${words}`}</span>
    </>
  );
}

function Entry({ page, address, narrow, end = false, attention = 0 }: EntryProps) {
  const { text } = useLanguage();
  const name = text(page.name);
  const Icon = page.icon;
  const words = attention > 0 && text('tasks-need-attention', { count: attention });
  return (
    <Hint text={words ? `${name}, ${words}` : name} placement="end" isOff={!narrow}>
      <Focusable>
        <NavLink to={address} end={end} className={styles.entry ?? ''}>
          {Icon && <Icon />}
          <span className={narrow ? styles.unseen : styles.label}>{name}</span>
          {page.planned && <span className={narrow ? styles.unseen : styles.planned}>{text('planned')}</span>}
          {words && <Count count={attention} words={words} narrow={narrow} isMarked />}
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

/** The saved views that the user has put here, with the number of their documents. */
function Views({ narrow }: { narrow: boolean }) {
  const { text } = useLanguage();
  const views = useShownViews('sidebar');
  const numbers = useViewNumbers(views);
  const isCounted = usePreference('saved_views.sidebar_views_show_count');
  if (!views.length) return null;
  return (
    <Group heading={text('title-saved-views')} narrow={narrow}>
      {views.map(({ id, name, icon }) => {
        const { [id]: count } = numbers;
        const words = count === undefined ? '' : text('document-count', { count });
        return (
          <li key={id}>
            <Hint text={words ? `${name}, ${words}` : name} placement="end" isOff={!narrow}>
              <Focusable>
                <NavLink to={`/view/${id}`} className={styles.entry ?? ''}>
                  <ViewPicture name={icon} />
                  <span className={narrow ? styles.unseen : styles.label} dir="auto">
                    {name}
                  </span>
                  {count !== undefined && <Count count={count} words={words} narrow={narrow} />}
                  {/* The name keeps its lines when the number comes. */}
                  {isCounted && count === undefined && !narrow && <span className={styles.count} />}
                </NavLink>
              </Focusable>
            </Hint>
          </li>
        );
      })}
    </Group>
  );
}

const loadOpenList = async () => (await import('../documents/open/list-part.tsx')).OpenDocumentsList;

/** The links to all pages that the user may open. `narrow` shows only their signs. */
export function Navigation({ narrow = false, onAbout }: { narrow?: boolean; onAbout: () => void }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const hidden = usePreference('sidebar.hidden_items');
  const list = useListAddress();
  const attention = useTasksNumber();
  const hasDocuments = useSyncExternalStore(subscribeToOpen, hasOpen);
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
                      {...(page.path === 'tasks' && { attention })}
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
            {id === 'work' && hasDocuments && (
              <LaterPart load={loadOpenList} waiting={null} narrow={narrow} />
            )}
            {views}
          </Fragment>
        );
      })}
      {typeof myself.settings.depaper_version === 'string' && (
        <LaterPart load={loadVersion} waiting={null} narrow={narrow} onAbout={onAbout} />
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
export function Sidebar({ onArrange, onAbout }: { onArrange: () => void; onAbout: () => void }) {
  const { text } = useLanguage();
  const narrow = usePreference('slim_sidebar');
  const save = useSaveOnTheSide();
  const label = text(narrow ? 'navigation-wide' : 'navigation-narrow');
  return (
    <div className={`${styles.sidebar} ${narrow ? styles.narrow : ''}`}>
      <Navigation narrow={narrow} onAbout={onAbout} />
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

import { useEffect, useRef } from 'react';
import { useLocation } from 'react-router';
import { TourButton } from '../frame/tour-start.tsx';
import { serverChoice } from '../frame/version.tsx';
import { hideable } from '../pages/table.ts';
import { ColorField } from '../parts/color-field.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { LanguageFields, type LanguageValues } from '../preferences/language-fields.tsx';
import { productColor } from '../preferences/theme.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { Group, Pick, Switch, VisibleList } from './fields.tsx';
import styles from './settings-page.module.css';
import { useForm } from './use-settings-form.ts';

export function GeneralSettings() {
  const { isChanged, isSaving } = useForm();
  const { text } = useLanguage();
  return (
    <div className={styles.columns}>
      <div>
        <Language />
        <Navigation />
        <Keys />
        <Group title={text('tour-title')}>
          <TourButton hasChanges={isChanged || isSaving} />
        </Group>
      </div>
      <div>
        <Appearance />
        <Search />
        <SavedViews />
        <Updates />
      </div>
    </div>
  );
}

function Language() {
  const { text } = useLanguage();
  const { value, change, isReadOnly } = useForm();
  const names = ['language', 'date_display.date_locale', 'date_display.date_format'] as const;
  const values = Object.fromEntries(names.map((name) => [name, value(name)])) as unknown as LanguageValues;
  return (
    <Group title={text('language-and-dates')}>
      <LanguageFields
        values={values}
        onChange={(changes) => {
          for (const name of names) {
            const next = changes[name];
            if (next !== undefined) change(name, next);
          }
        }}
        isReadOnly={isReadOnly}
      />
    </Group>
  );
}

function Appearance() {
  const { text } = useLanguage();
  const { value, unclearColor, changeColor, isReadOnly } = useForm();
  return (
    <Group title={text('settings-appearance')}>
      <Switch name="dark_mode.use_system" label={text('theme-system')} />
      {!value('dark_mode.use_system') && <Switch name="dark_mode.enabled" label={text('theme-dark')} />}
      <Switch name="dark_mode.thumb_inverted" label={text('theme-invert')} hint={text('theme-invert-hint')} />
      <ColorField
        label={text('theme-color')}
        hint={text('theme-color-hint')}
        value={unclearColor ?? value('theme.color')}
        onChange={changeColor}
        standard={productColor}
        isReadOnly={isReadOnly}
      />
    </Group>
  );
}

function Navigation() {
  const { text } = useLanguage();
  const myself = useMyself();
  return (
    <Group title={text('settings-navigation')}>
      <Switch name="slim_sidebar" label={text('navigation-narrow')} />
      <VisibleList
        name="sidebar.hidden_items"
        title={text('settings-entries')}
        hint={text('settings-entries-hint')}
        options={hideable(myself).map(({ id, name }) => ({ id, label: text(name) }))}
      />
    </Group>
  );
}

function Keys() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-keys')}>
      <Switch name="depaper.single_keys" label={text('single-keys')} hint={text('single-keys-hint')} />
    </Group>
  );
}

function Search() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-search')}>
      <Switch name="search.db_only" label={text('search-by-title')} hint={text('search-by-title-hint')} />
      <Pick
        name="search.more_link"
        label={text('search-more')}
        hint={text('search-more-hint')}
        options={[
          { id: 'title-content', label: text('search-text') },
          { id: 'advanced', label: text('search-query') },
        ]}
      />
    </Group>
  );
}

function SavedViews() {
  const { text } = useLanguage();
  return (
    <Group title={text('title-saved-views')}>
      <Switch name="saved_views.warn_on_unsaved_change" label={text('views-warn')} />
      <Switch name="saved_views.sidebar_views_show_count" label={text('views-count')} />
    </Group>
  );
}

/** Other parts of the interface lead here with this hash. */
const updateHash = 'update-checking';

/** The administrator can answer for everybody who has not decided. That is still no decision of the user. */
function Updates() {
  const { text } = useLanguage();
  const { settings } = useMyself();
  const { value, change, isReadOnly } = useForm();
  const { hash, key } = useLocation();
  const group = useRef<HTMLElement>(null);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each click on such a link leads here again
  useEffect(() => {
    if (hash !== `#${updateHash}`) return;
    group.current?.scrollIntoView();
    group.current?.focus({ preventScroll: true });
  }, [hash, key]);
  const answer = serverChoice(settings.update_checking);
  const undecided =
    typeof answer === 'boolean'
      ? text('updates-server', { answer: text(answer ? 'yes' : 'no') })
      : text('updates-undecided');
  const own = value('update_checking.enabled');
  const label = text('updates-check');
  return (
    <Group title={text('settings-updates')} id={updateHash} ref={group}>
      <SelectField
        label={label}
        hint={text('updates-reason')}
        value={own === null ? 'undecided' : own ? 'yes' : 'no'}
        onChange={(next) => change('update_checking.enabled', next === 'undecided' ? null : next === 'yes')}
        groups={[
          {
            title: label,
            options: [
              { id: 'undecided', label: undecided },
              { id: 'yes', label: text('yes') },
              { id: 'no', label: text('no') },
            ],
          },
        ]}
        isReadOnly={isReadOnly}
      />
    </Group>
  );
}

import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import {
  type ConfigurationSection,
  configurationSections,
  isConfigurationSection,
} from '../pages/configuration.ts';
import { ActionButton } from '../parts/button.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsLeaving } from '../parts/here.ts';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { Tabs } from '../parts/tabs.tsx';
import { Group } from '../settings/fields.tsx';
import styles from '../settings/settings-page.module.css';
import { useLanguage } from '../text/language.tsx';
import { Logo } from './logo.tsx';
import { SettingField, useValueText } from './setting-field.tsx';
import { parts, type Setting, sectionOf, settings } from './table.ts';
import {
  type ConfigurationForm,
  configurationPath,
  FormContext,
  rightToSave,
  useConfigurationForm,
  useForm,
} from './use-configuration-form.ts';

const sections = Object.keys(configurationSections) as ConfigurationSection[];

/** The settings of the whole installation. One form has all parts, so one save is enough for them. */
export function ConfigurationPage() {
  const { text } = useLanguage();
  const { section = '' } = useParams();
  const shown = isConfigurationSection(section) ? section : 'general';
  const form = useConfigurationForm();
  const navigate = useNavigate();
  const formId = useId();
  const isLeaving = useIsLeaving(configurationPath, true);
  const area = useRef<HTMLDivElement>(null);
  /** The setting that gets the focus as soon as its part is on the page. */
  const [sought, setSought] = useState<Setting>();
  // biome-ignore lint/correctness/useExhaustiveDependencies: the field can be in the part that opens now
  useEffect(() => {
    if (!sought) return;
    const block = area.current?.querySelector(`[data-setting="${sought}"]`);
    const field = block?.querySelector<HTMLElement>('input, textarea, button');
    if (!field) return;
    setSought(undefined);
    field.scrollIntoView({ block: 'center' });
    field.focus({ preventScroll: true });
  }, [sought, shown]);
  const seek = (name: Setting) => {
    navigate(`${configurationPath}/${sectionOf(name)}`, { replace: true });
    setSought(name);
  };

  const title = text('title-configuration');
  const { stored, loading, isReadOnly } = form;
  return (
    <FormContext value={form}>
      <div className={styles.page}>
        <PageTitle page={title} />
        <div className={styles.top}>
          <h1>{title}</h1>
          <Tabs label={text('config-parts')}>
            {sections.map((name) => (
              <Link
                key={name}
                to={`${configurationPath}/${name}`}
                replace
                aria-current={name === shown ? 'page' : undefined}
              >
                {text(configurationSections[name])}
              </Link>
            ))}
          </Tabs>
        </div>
        {/* Firefox stops with Tab at each area that scrolls. The fields take the keyboard here. */}
        <div key={shown} ref={area} className={styles.area} tabIndex={-1} inert={isLeaving}>
          {stored ? (
            <form
              id={formId}
              inert={form.isSaving}
              className={styles.form}
              onSubmit={(event: FormEvent) => {
                event.preventDefault();
                if (form.incomplete.length === 0) form.save();
              }}
              noValidate
            >
              {isReadOnly && (
                <Message kind="info">{text('config-read-only', { right: rightToSave })}</Message>
              )}
              <Part section={shown} />
            </form>
          ) : loading.error ? (
            <Failure error={loading.error} onRetry={loading.again} />
          ) : (
            <Loading />
          )}
        </div>
        {/* The right can go away with the answer to a save. The reason and the way back stay. */}
        {stored && (!isReadOnly || form.isChanged) && <SaveBar form={form} formId={formId} onSeek={seek} />}
      </div>
    </FormContext>
  );
}

function RemoteStatus() {
  const { text } = useLanguage();
  const { stored } = useForm();
  const reason = stored?.settings_in_use.remote_ocr_engine?.inactive_reason;
  if (!reason) return null;
  if (reason === 'disabled') return <p>{text('config-remote-off')}</p>;
  const message =
    reason === 'approval_required'
      ? text('config-remote-approval')
      : reason === 'key_required'
        ? text('config-remote-key')
        : text('config-remote-incomplete');
  return <Message kind="info">{message}</Message>;
}

function Part({ section }: { section: ConfigurationSection }) {
  const { text } = useLanguage();
  const groups = parts[section].map(({ title, settings: names, planned = [], note }) => (
    <Group key={title} title={text(title)} planned={planned}>
      {note && <p>{text(note)}</p>}
      {title === 'config-remote' && <RemoteStatus />}
      {names.map((name) => (
        <SettingField key={name} name={name} />
      ))}
    </Group>
  ));
  if (section === 'general') groups.push(<Logo key="logo" />);
  const half = Math.ceil(groups.length / 2);
  return (
    <>
      {section === 'ocr' && (
        <Message kind="info">{text('config-counts-for-new', { action: text('read-again') })}</Message>
      )}
      <div className={styles.columns}>
        <div>{groups.slice(0, half)}</div>
        <div>{groups.slice(half)}</div>
      </div>
    </>
  );
}

/** Two groups can have a field with the same name, so the group belongs to it. */
function useFullName(): (name: Setting) => string {
  const { text } = useLanguage();
  return (name) => {
    const group = parts[sectionOf(name)].find((part) => part.settings.includes(name));
    const field = text(settings[name].label);
    return group ? text('config-field-of', { group: text(group.title), field }) : field;
  };
}

interface SaveProps {
  form: ConfigurationForm;
  onSeek: (name: Setting) => void;
}

/** The buttons for all parts, and what the last save did. */
function SaveBar({ form, formId, onSeek }: SaveProps & { formId: string }) {
  const { text } = useLanguage();
  const stays = useFocusStays();
  const isIdle = !form.isChanged || form.isSaving;
  return (
    <footer {...stays} className={styles.end}>
      <SaveMessages form={form} onSeek={onSeek} />
      <div className={styles.actions}>
        <ActionButton
          main
          type="submit"
          form={formId}
          isDisabled={isIdle || form.isReadOnly || form.incomplete.length > 0 || form.refused.length > 0}
        >
          {text(form.isSaving ? 'saving' : 'save')}
        </ActionButton>
        <ActionButton isDisabled={isIdle} onPress={form.cancel}>
          {text('cancel')}
        </ActionButton>
        <p role="status" className={styles.saved}>
          {form.isSaved && text('saved')}
        </p>
      </div>
    </footer>
  );
}

/** What stands in the way of a save. The entries are still in the fields. */
function SaveMessages({ form, onSeek }: SaveProps) {
  const { text } = useLanguage();
  const fullName = useFullName();
  const valueText = useValueText();
  const list = (names: readonly Setting[]) => names.map(fullName).join(', ');
  const show = ([first]: readonly Setting[]) =>
    first && <ActionButton onPress={() => onSeek(first)}>{text('show-field')}</ActionButton>;
  const { incomplete, refused, conflicts, stored } = form;
  if (incomplete.length > 0) {
    return (
      <Message kind="info" actions={show(incomplete)}>
        {text('config-incomplete', { fields: list(incomplete) })}
      </Message>
    );
  }
  if (conflicts.length > 0) {
    return (
      <Message
        kind="alarm"
        actions={
          <>
            <ActionButton onPress={() => form.settle(false)}>{text('conflict-take')}</ActionButton>
            <ActionButton onPress={() => form.settle(true)}>{text('conflict-keep')}</ActionButton>
          </>
        }
      >
        <p>{text('label-conflict')}</p>
        {conflicts.map((name) => (
          <p key={name}>
            {text('label-conflict-value', {
              field: fullName(name),
              value: stored?.[name] === null ? text('config-not-set') : valueText(name, stored?.[name]),
            })}
          </p>
        ))}
      </Message>
    );
  }
  if (refused.length > 0) {
    return (
      <Message kind="alarm" actions={show(refused)}>
        {text('config-refused', { fields: list(refused) })}
      </Message>
    );
  }
  if (form.isUnanswered) return <Message kind="alarm">{text('save-unanswered')}</Message>;
  if (!form.error) return null;
  return (
    <Failure error={form.error} onRetry={form.save}>
      <p>{text('entries-kept')}</p>
    </Failure>
  );
}

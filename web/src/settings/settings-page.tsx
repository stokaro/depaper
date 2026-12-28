import {
  type ComponentType,
  type FormEvent,
  type MouseEvent,
  useEffect,
  useId,
  useRef,
  useState,
} from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { isSettingsSection, type SettingsSection, settingsSections } from '../pages/settings.ts';
import { AtEnd } from '../parts/at-end.tsx';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsLeaving } from '../parts/here.ts';
import { Failure, Message } from '../parts/message.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { Tabs } from '../parts/tabs.tsx';
import { StatusButton } from '../system/status-button.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { DocumentSettings } from './documents.tsx';
import { GeneralSettings } from './general.tsx';
import { NotificationSettings } from './notifications.tsx';
import { PermissionSettings } from './permissions.tsx';
import styles from './settings-page.module.css';
import {
  FormContext,
  type OpenField,
  rightToSave,
  type SettingsForm,
  settingsPath,
  useSettingsForm,
} from './use-settings-form.ts';

const parts: Record<SettingsSection, ComponentType> = {
  general: GeneralSettings,
  documents: DocumentSettings,
  permissions: PermissionSettings,
  notifications: NotificationSettings,
};

const names = Object.keys(settingsSections) as SettingsSection[];

/** The preferences of the user. One form has all parts, so an entry stays while the user looks at another part. */
export function SettingsPage() {
  const { text } = useLanguage();
  const { section = '' } = useParams();
  const shown = isSettingsSection(section) ? section : 'general';
  const form = useSettingsForm();
  const navigate = useNavigate();
  const formId = useId();
  const isLeaving = useIsLeaving(settingsPath, true);
  const area = useRef<HTMLDivElement>(null);
  /** The part that the user wants to open, while the question about the entries is open. */
  const [target, setTarget] = useState<SettingsSection>();
  /** The entries that the user wants to save later. Nobody asks about them again. */
  const [postponed, setPostponed] = useState<unknown>();
  /** A save has stopped at a field, and it gets the focus as soon as it is on the page. */
  const [isSought, setSought] = useState(false);

  const goTo = (part: SettingsSection) => navigate(`${settingsPath}/${part}`, { replace: true });
  const seek = () => {
    goTo(form.open.includes('color') ? 'general' : 'permissions');
    setSought(true);
  };
  // biome-ignore lint/correctness/useExhaustiveDependencies: the field can be in the part that opens now
  useEffect(() => {
    const field = isSought && area.current?.querySelector<HTMLElement>('input[aria-invalid="true"]');
    if (!field) return;
    setSought(false);
    field.scrollIntoView({ block: 'center' });
    field.focus({ preventScroll: true });
  }, [isSought, shown]);

  const save = (then?: () => void) => {
    setSought(false);
    if (!form.save(then)) seek();
  };
  const ask = (event: MouseEvent, part: SettingsSection) => {
    // The browser opens another tab for these.
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    // A save that is under way goes on behind the other part.
    if (part === shown || !form.isChanged || form.isSaving || form.entries === postponed) return;
    event.preventDefault();
    setTarget(part);
  };
  const close = () => setTarget(undefined);

  const title = text('title-settings');
  const Part = parts[shown];
  return (
    <FormContext value={form}>
      <div className={styles.page}>
        <PageTitle page={title} />
        <div className={styles.top}>
          <div className={styles.title}>
            <h1>{title}</h1>
            <StatusButton />
          </div>
          <Tabs label={text('settings-parts')}>
            {names.map((name) => (
              <Link
                key={name}
                to={`${settingsPath}/${name}`}
                replace
                aria-current={name === shown ? 'page' : undefined}
                onClick={(event) => ask(event, name)}
              >
                {text(settingsSections[name])}
              </Link>
            ))}
          </Tabs>
        </div>
        {/* Firefox stops with Tab at each area that scrolls. The fields take the keyboard here. */}
        <div key={shown} ref={area} className={styles.area} tabIndex={-1} inert={isLeaving}>
          <form
            id={formId}
            className={styles.form}
            onSubmit={(event: FormEvent) => {
              event.preventDefault();
              save();
            }}
            noValidate
          >
            {form.isReadOnly && (
              <Message kind="info">{text('settings-read-only', { right: rightToSave })}</Message>
            )}
            <Part />
          </form>
        </div>
        {/* The right can go away with the answer to a save. The reason and the way back stay. */}
        {(!form.isReadOnly || form.isChanged) && (
          <SaveBar form={form} formId={formId} onRetry={() => save()} onSeek={seek} />
        )}
      </div>
      <Dialog
        isAlert
        title={text('settings-switch-title')}
        isOpen={target !== undefined}
        onClose={close}
        actions={
          <>
            <ActionButton
              main
              onPress={() => {
                close();
                if (target) save(() => goTo(target));
              }}
            >
              {text('settings-switch-save')}
            </ActionButton>
            <ActionButton
              onPress={() => {
                close();
                setPostponed(form.entries);
                if (target) goTo(target);
              }}
            >
              {text('settings-switch-later')}
            </ActionButton>
            <ActionButton onPress={close}>{text('unsaved-stay')}</ActionButton>
          </>
        }
      >
        <p>{text('settings-switch-reason')}</p>
      </Dialog>
    </FormContext>
  );
}

const labels = {
  color: 'theme-color',
  owner: 'column-owner',
  view_users: 'access-users',
  change_users: 'access-users',
  view_groups: 'access-groups',
  change_groups: 'access-groups',
} as const satisfies Record<OpenField, MessageId>;

interface SaveProps {
  form: SettingsForm;
  onRetry: () => void;
  onSeek: () => void;
}

/** The buttons for all parts, and what the last save did. */
function SaveBar({ form, formId, ...messages }: SaveProps & { formId: string }) {
  const { text } = useLanguage();
  // "Try again" goes away with its message, and "Cancel" with the right to save.
  const stays = useFocusStays();
  const isIdle = !form.isChanged || form.isSaving;
  return (
    <AtEnd stays={stays} messages={<SaveMessages form={form} {...messages} />}>
      <div className={styles.actions}>
        <ActionButton main type="submit" form={formId} isDisabled={isIdle || form.isReadOnly}>
          {text(form.isSaving ? 'saving' : 'save')}
        </ActionButton>
        <ActionButton isDisabled={isIdle} onPress={form.cancel}>
          {text('cancel')}
        </ActionButton>
        <p role="status" className={styles.saved}>
          {form.saved && text('saved')}
        </p>
      </div>
    </AtEnd>
  );
}

/** What stands in the way of a save. The entries are still in the fields. */
function SaveMessages({ form, onRetry, onSeek }: SaveProps) {
  const { text } = useLanguage();
  const { error, isStopped, open, saved } = form;
  if (isStopped) {
    const fields = [...new Set(open.map((field) => text(labels[field])))].join(', ');
    return (
      <Message kind="alarm" actions={<ActionButton onPress={onSeek}>{text('show-field')}</ActionButton>}>
        {text('open-stops', { fields })}
      </Message>
    );
  }
  if (error) {
    return (
      <Failure error={error} onRetry={onRetry}>
        <p>{text('entries-kept')}</p>
      </Failure>
    );
  }
  if (!saved?.hasNewLanguage) return null;
  return (
    <Message
      kind="good"
      actions={<ActionButton onPress={() => location.reload()}>{text('load-again')}</ActionButton>}
    >
      {text('settings-language-saved')}
    </Message>
  );
}

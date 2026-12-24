import { usePeople } from '../parts/people.ts';
import type { Sharing } from '../parts/sharing.ts';
import { SharingFields } from '../parts/sharing-fields.tsx';
import { accessPreferences } from '../preferences/new-objects.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './settings-page.module.css';
import { useForm } from './use-settings-form.ts';

export function PermissionSettings() {
  const { text } = useLanguage();
  const people = usePeople();
  const { value, change, typed, type, isReadOnly } = useForm();
  const owner = value(accessPreferences.owner);
  const sharing: Sharing = {
    // Without a choice, new objects belong to their author.
    owner: owner === undefined ? people.myself.id : owner,
    view_users: value(accessPreferences.view_users),
    view_groups: value(accessPreferences.view_groups),
    change_users: value(accessPreferences.change_users),
    change_groups: value(accessPreferences.change_groups),
  };
  return (
    <div className={styles.access}>
      <p>{text('access-of-new')}</p>
      <p>{text('access-of-new-open')}</p>
      <SharingFields
        value={sharing}
        // The warning before somebody gives an own object away fits here too.
        storedOwner={people.myself.id}
        onChange={(field, next) => change(accessPreferences[field], next as never)}
        typed={typed}
        onTyped={type}
        people={people}
        isReadOnly={isReadOnly}
      />
    </div>
  );
}

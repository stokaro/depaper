import { useLanguage } from '../text/language.tsx';
import { Group, Switch } from './fields.tsx';

export function NotificationSettings() {
  const { text } = useLanguage();
  return (
    <Group title={text('settings-imports')}>
      <Switch
        name="notifications.consumer_success"
        label={text('notify-done')}
        hint={text('notify-done-hint')}
      />
      <Switch
        name="notifications.consumer_failed"
        label={text('notify-failed')}
        hint={text('notify-failed-hint')}
      />
    </Group>
  );
}

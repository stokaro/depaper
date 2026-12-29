import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import { api, body } from '../api/client.ts';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useMyself, usePreference } from '../start/app.tsx';

export const project = 'https://github.com/stokaro/depaper';
export const allReleases = `${project}/releases`;
export const releasePage = (tag: string) => `${allReleases}/tag/${encodeURIComponent(tag)}`;

export function serverChoice(setting: unknown): boolean | null {
  if (setting && typeof setting === 'object' && 'backend_setting' in setting) {
    const answer = setting.backend_setting;
    if (typeof answer === 'boolean') return answer;
  }
  return null;
}

export function useVersion() {
  const { preferences } = useApp();
  const { settings } = useMyself();
  const build = typeof settings.depaper_version === 'string' ? settings.depaper_version : '';
  const choice = usePreference('update_checking.enabled') ?? serverChoice(settings.update_checking);
  const last = usePreference('whats_new.last_seen_version');
  const save = useSaveOnTheSide();
  const initialized = useRef(false);
  const mark = () => save({ 'whats_new.last_seen_version': build });
  useEffect(() => {
    if (!last && build && !initialized.current && preferences.canSave) {
      initialized.current = true;
      mark();
    }
  });
  const changed = last && last !== build;
  // A check belongs to this tab. The drawer, focus and a reconnect must not repeat it.
  const check = useQuery({
    queryKey: ['remote-version'],
    queryFn: async () => body(await api.GET('/api/remote_version/')),
    enabled: choice === true && !!build,
    staleTime: 'static',
    gcTime: Infinity,
    retry: false,
    retryOnMount: false,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  const update = choice && check.data?.update_available ? check.data.version : undefined;
  return { build, choice, checking: check.isFetching, update, dismiss: changed ? mark : undefined };
}

/** On phones the navigation is absent at startup. */
export function CheckVersion() {
  useVersion();
  return null;
}

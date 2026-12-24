import { useMutation } from '@tanstack/react-query';
import { createContext, useContext, useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { useIsHere } from '../parts/here.ts';
import type { Sharing, SharingTyped } from '../parts/sharing.ts';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { hasOtherLanguage } from '../preferences/language-fields.tsx';
import { type Preference, type PreferenceValue, readPreference } from '../preferences/table.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';

/** The address of the page. All its parts are below it. */
export const settingsPath = '/settings';

/** The right that the server asks for when somebody saves preferences. */
export const rightToSave = 'add_uisettings';

function isSame(one: unknown, other: unknown): boolean {
  if (!Array.isArray(one) || !Array.isArray(other)) return one === other;
  return one.length === other.length && one.every((entry) => other.includes(entry));
}

/** A field with a text that is no value: the color, or a name of a user or a group that does not exist. */
export type OpenField = 'color' | keyof Sharing;

/**
 * The entries of the user on all parts of the page. They are in the store of the preferences, because the
 * interface shows some of them at once. The store keeps nothing of them after a save or when the page closes.
 */
export function useSettingsForm() {
  const { preferences } = useApp();
  const { text, code } = useLanguage();
  const myself = useMyself();
  const kept = useSyncExternalStore(preferences.subscribe, preferences.kept);
  const tried = useSyncExternalStore(preferences.subscribe, preferences.tried);
  const [unclear, setUnclear] = useState<Unclear>();
  const [typed, setTyped] = useState<SharingTyped>({});
  const [isStopped, setStopped] = useState(false);
  /** The page then has a language that this user has never chosen. "Language of the browser" is a change. */
  const [isOther, setOther] = useState(() => hasOtherLanguage(readPreference(kept, 'language'), code));
  useEffect(() => () => preferences.takeBack(), [preferences]);

  const open: OpenField[] = [
    ...(unclear ? (['color'] as const) : []),
    ...(Object.keys(typed) as (keyof Sharing)[]),
  ];
  const isChanged = Object.keys(tried).length > 0 || open.length > 0;
  const entries = useMemo(() => ({ tried, unclear, typed }), [tried, unclear, typed]);
  useUnsaved(isChanged, settingsPath);
  const isHere = useIsHere(settingsPath, true);

  const save = useMutation({
    mutationFn: async () => {
      const hasNewLanguage = Object.hasOwn(preferences.tried(), 'language');
      await preferences.saveTried();
      return { hasNewLanguage };
    },
    onSuccess: ({ hasNewLanguage }) => {
      if (hasNewLanguage) setOther(false);
      // The page itself says it, but not to a user who has left it.
      if (!isHere()) notify({ kind: 'good', text: text('settings-saved') });
    },
  });

  /** A page that is about to go takes no entry, because nobody would save it or ask about it. */
  const enter = (change: () => void) => {
    if (!isHere()) return;
    if (save.isSuccess) save.reset();
    change();
  };
  /** Whether a value is the one that counts without an entry. */
  const isKept = <Name extends Preference>(name: Name, value: PreferenceValue<Name>): boolean => {
    const present = readPreference(kept, name);
    if (name === 'language' && isOther && !present) return false;
    // Without a choice, new objects belong to their author.
    if (name === 'permissions.default_owner' && present === undefined) return value === myself.user.id;
    return isSame(value, present);
  };
  const put = <Name extends Preference>(name: Name, value: PreferenceValue<Name>) => {
    if (isKept(name, value)) preferences.takeBack(name);
    else preferences.tryOut({ [name]: value });
  };

  return {
    isReadOnly: !preferences.canSave || !may(myself, rightToSave),
    /** The entry of the user, or what is saved. */
    value: <Name extends Preference>(name: Name): PreferenceValue<Name> =>
      (Object.hasOwn(tried, name) ? tried[name] : readPreference(kept, name)) as PreferenceValue<Name>,
    change: <Name extends Preference>(name: Name, value: PreferenceValue<Name>) =>
      enter(() => put(name, value)),
    /** A text that is no color yet. Until it is one, the interface has the color before it. */
    unclearColor: unclear,
    changeColor: (next: string | Unclear) =>
      enter(() => {
        setUnclear(isUnclear(next) ? next : undefined);
        if (!isUnclear(next)) put('theme.color', next);
      }),
    typed,
    type: (field: keyof Sharing, next: Typed | undefined) =>
      enter(() =>
        setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
      ),
    /** What the user has to complete before anything can be saved. */
    open,
    /** The last try to save has sent nothing because of these fields. */
    isStopped: isStopped && open.length > 0,
    isChanged,
    /** Another object after each change. */
    entries,
    isSaving: save.isPending,
    saved: save.isSuccess && !isChanged ? save.data : undefined,
    error: save.error,
    /** Returns false if a field is not complete. `then` runs after the save, if the page is still there. */
    save: (then?: () => void): boolean => {
      if (!isChanged || save.isPending) return true;
      setStopped(open.length > 0);
      if (open.length > 0) {
        // The reason of an earlier failure is not the present one.
        save.reset();
        return false;
      }
      save.mutate(undefined, { onSuccess: () => isHere() && then?.() });
      return true;
    },
    cancel: () => {
      setUnclear(undefined);
      setTyped({});
      save.reset();
      preferences.takeBack();
    },
  };
}

export type SettingsForm = ReturnType<typeof useSettingsForm>;

export const FormContext = createContext<SettingsForm | undefined>(undefined);

export function useForm(): SettingsForm {
  const form = useContext(FormContext);
  if (!form) throw new Error('This part needs the form of the settings page');
  return form;
}

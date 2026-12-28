import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { createContext, useContext, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { isAway, RequestError } from '../api/failure.ts';
import { myselfQuery } from '../api/queries.ts';
import {
  conflicts,
  type Draft,
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  newDraft,
  refresh,
  refreshAfter,
  shown,
  stillUnanswered,
  Unanswered,
} from '../documents/draft.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { useIsHere } from '../parts/here.ts';
import { isUnclear } from '../parts/unclear.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { isMask, problemOf } from './checks.ts';
import { configurationQuery, readConfiguration, saveConfiguration, saveLogo } from './requests.ts';
import { type Configuration, type Fields, fieldsOf, isSetting, type Setting, settings } from './table.ts';

/** The address of the page. All its parts are below it. */
export const configurationPath = '/config';

/** The right that the server asks for when somebody saves the configuration. */
export const rightToSave = 'change_applicationconfiguration';

/** Somebody else has changed the same setting. The user has to decide before anything can be saved. */
class Stop extends Error {}

const isSecret = (name: Setting) => settings[name].form === 'secret';

/** Nobody can see a secret, so nobody can compare two of them. The last one counts. */
const openConflicts = (draft: Draft<Fields>): Setting[] => conflicts(draft).filter((name) => !isSecret(name));

/**
 * The entries of the user on all parts of the page. A save reads the configuration first and sends only what the
 * user has changed. So a setting that somebody else changes at the same time stays as they want it.
 */
export function useConfigurationForm() {
  const queries = useQueryClient();
  const { text } = useLanguage();
  const { number } = useFormats();
  const myself = useMyself();
  const [stored, setStored] = useState<Configuration>();
  const [logo, setLogo] = useState<Configuration>();
  // The logo section can close and open again before the server replies.
  const logoChange = useMutation({
    mutationFn: saveLogo,
    onSuccess: (answer: Configuration) => {
      setLogo(answer);
      void queries.invalidateQueries({ queryKey: myselfQuery.queryKey });
    },
  });
  const [draft, setDraft] = useState<Draft<Fields>>();
  const [sent, setSent] = useState<Partial<Fields>>({});
  const first = useQuery({ ...configurationQuery, enabled: !draft });
  if (!draft && first.data && !first.isFetching) {
    setStored(first.data);
    setDraft(newDraft(fieldsOf(first.data)));
  }
  const isHere = useIsHere(configurationPath, true);

  /** Takes a new answer of the server over. What the user has typed meanwhile stays. */
  const take = (answer: Configuration, saved: Partial<Fields> = {}) => {
    setStored(answer);
    setDraft((present) => present && refresh(present, fieldsOf(answer), saved));
    // The title, the logo and some choices of the interface come from here.
    void queries.invalidateQueries({ queryKey: myselfQuery.queryKey });
  };

  /** The state of React comes a moment after a press, and a second press can be faster. */
  const isSending = useRef(false);
  const save = useMutation({
    mutationFn: async ({ entered, lost }: { entered: Draft<Fields>; lost: Draft<Fields> | undefined }) => {
      const now = await readConfiguration().catch((error) => {
        throw stillUnanswered(error, lost);
      });
      const latest = refreshAfter(entered, fieldsOf(now), lost);
      // The page goes the same step, so that it shows what is sent now.
      flushSync(() => {
        setStored(now);
        // The fresh read includes all earlier logo changes. A reply received since this
        // read began still belongs to the separate logo request.
        setLogo((present) => (present === logo ? undefined : present));
        setDraft(latest);
      });
      if (openConflicts(latest).length > 0) throw new Stop();
      const { edits } = latest;
      if (!isChanged(latest)) return { answer: now, edits };
      setSent(edits);
      try {
        return { answer: await saveConfiguration(edits), edits };
      } catch (error) {
        if (!isAway(error)) throw error;
        // The server can have the change, although no answer came. A secret never comes back, so a change with
        // one stays open.
        const after = await readConfiguration().catch(() => undefined);
        if (!after || !hasArrived(latest, fieldsOf(after))) throw new Unanswered(latest);
        return { answer: after, edits };
      }
    },
    onSuccess: ({ answer, edits }) => {
      take(answer, edits);
      // The page itself says it, but not to a user who has left it.
      if (!isHere()) notify({ kind: 'good', text: text('config-saved') });
    },
    onSettled: () => {
      isSending.current = false;
    },
    // The entries can have a secret, so they go with the page.
    gcTime: 0,
  });

  const { error } = save;
  const lost = error instanceof Unanswered ? (error.sent as Draft<Fields>) : undefined;
  const values = draft && shown(draft);
  const hasChange = !!draft && isChanged(draft);
  const refused = error instanceof RequestError ? error.reasons : {};
  useUnsaved(hasChange, configurationPath);

  /** A reason is about the value that the server got, and not about a newer one. */
  const isPresent = (name: Setting) => !!draft && name in draft.edits && draft.edits[name] === sent[name];
  const reasons = Object.fromEntries(
    Object.entries(refused).filter(([name]) => isSetting(name) && isPresent(name)),
  ) as Partial<Record<Setting, string>>;
  /** The reasons stand at their fields, and go away there. */
  const isAtField = Object.keys(refused).some(isSetting);
  const edited = Object.keys(draft?.edits ?? {}) as Setting[];
  const problem = (name: Setting) => {
    // The server takes this for the text that it shows itself, and would change nothing.
    if (isSecret(name) && edited.includes(name) && isMask(String(values?.[name] ?? '').trim()))
      return text('config-key-hidden');
    return values && problemOf(name, values[name], { text, number });
  };

  return {
    isReadOnly: !may(myself, rightToSave),
    loading: { error: first.error, again: () => void first.refetch() },
    /** What the server had at the last answer. */
    // The logo travels separately. Its reply can predate a successful save of the other fields.
    stored:
      stored && logo
        ? {
            ...stored,
            app_logo: logo.app_logo,
            settings_in_use: { ...stored.settings_in_use, app_logo: logo.settings_in_use.app_logo! },
          }
        : stored,
    logoChange,
    /** The entry of the user, or what is saved. */
    value: (name: Setting): unknown => values?.[name] ?? null,
    change: (name: Setting, value: unknown) => {
      // A page that is about to go takes no entry, because nobody would save it or ask about it.
      if (!isHere() || isSending.current) return;
      if (save.isSuccess) save.reset();
      setDraft((present) => present && edit(present, name, value as Fields[Setting]));
    },
    /** What is wrong with the present entry. */
    reason: (name: Setting): string | undefined => problem(name) ?? reasons[name],
    /** Nothing can be saved before these are right. A wrong value that is saved already does not count. */
    incomplete: edited.filter((name) => isUnclear(values?.[name]) || !!problem(name)),
    refused: Object.keys(reasons) as Setting[],
    /** Settings that somebody else has changed too. */
    conflicts: draft ? openConflicts(draft) : [],
    /** Answers all these conflicts at once. */
    settle: (keepsOwn: boolean) =>
      setDraft(
        (present) =>
          present &&
          openConflicts(present).reduce(
            (next, name) =>
              keepsOwn ? keepOwn(next, name, present.stored[name]) : edit(next, name, present.stored[name]),
            present,
          ),
      ),
    isChanged: hasChange,
    isSaving: save.isPending,
    isSaved: save.isSuccess && !hasChange,
    isUnanswered: !!lost && hasChange,
    /** Why the last save has failed. The reasons at the fields are not here. */
    error: !hasChange || error instanceof Stop || lost || isAtField ? null : save.error,
    save: () => {
      if (
        !draft ||
        !hasChange ||
        isSending.current ||
        Object.keys(reasons).length ||
        !may(myself, rightToSave)
      )
        return;
      isSending.current = true;
      save.mutate({ entered: draft, lost });
    },
    cancel: () => {
      save.reset();
      setDraft((present) => present && newDraft(present.stored));
    },
    /** Whether the server has a secret here that nobody can read. */
    hasSecret: (name: Setting) => isMask(draft?.stored[name]),
  };
}

export type ConfigurationForm = ReturnType<typeof useConfigurationForm>;

export const FormContext = createContext<ConfigurationForm | undefined>(undefined);

export function useForm(): ConfigurationForm {
  const form = useContext(FormContext);
  if (!form) throw new Error('This part needs the form of the configuration page');
  return form;
}

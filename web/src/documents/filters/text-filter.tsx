import { useQuery } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useId, useRef, useState } from 'react';
import { Input, type Selection, TextField } from 'react-aria-components';
import { documentRootQuery, titlesQuery } from '../../api/queries.ts';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { useIsHere } from '../../parts/here.ts';
import { CrossIcon, DownIcon, SearchIcon } from '../../parts/icons.tsx';
import { Action, MenuOf, MenuPart } from '../../parts/menu.tsx';
import type { MessageId } from '../../text/catalog.ts';
import { useLanguage } from '../../text/language.tsx';
import type { Filters } from '../list-address.ts';
import {
  hasMode,
  isReady,
  readText,
  type SerialTest,
  type TextChoice,
  type TextMode,
  writeText,
} from './choices.ts';
import styles from './text-filter.module.css';
import { useQueryField } from './use-query-field.ts';

/** Milliseconds after the last key, until the list follows. */
const patience = 500;

/** `similar` starts at a document, so it is not in the menu. */
const modes = {
  title: 'search-title',
  text: 'search-text',
  serial: 'search-serial',
  type: 'search-type',
  query: 'search-query',
  duplicates: 'search-duplicates',
} as const satisfies Partial<Record<TextMode, MessageId>>;

const tests = {
  is: 'serial-is',
  empty: 'serial-empty',
  any: 'serial-any',
  above: 'serial-above',
  below: 'serial-below',
} as const satisfies Record<SerialTest, MessageId>;

const nothing: TextChoice = { mode: 'text', value: '', test: 'is' };
const only = (selection: Selection) => (selection === 'all' ? undefined : [...selection][0]);
const needsNoText = ({ mode, test }: TextChoice) =>
  mode === 'duplicates' || (mode === 'serial' && (test === 'empty' || test === 'any'));

/** A choice as the address keeps it, to see whether it is the one that this field has written. */
const written = (choice: TextChoice) => JSON.stringify(Object.entries(writeText(choice)));

interface TextFilterProps {
  filters: Filters;
  /** `isTyping` is for a change that the user has not finished, so that it gives no step in the history. */
  onChange: (removed: string[], set: Filters, isTyping: boolean) => void;
  /** Lets the user type at once when the page opens. */
  hasFocus: boolean;
  /** The address of the page with this list. */
  path: string;
}

export function TextFilter({ filters, onChange, hasFocus, path }: TextFilterProps) {
  const { text } = useLanguage();
  const hintId = useId();
  const input = useRef<HTMLInputElement>(null);
  const read = readText(filters);
  const applied = read ? written(read.choice) : '[]';
  const [choice, setChoice] = useState(read?.choice ?? nothing);
  /** The last state of the address that this field has seen, and the one that it has asked for. */
  const [seen, setSeen] = useState(applied);
  const [asked, setAsked] = useState(applied);
  if (seen !== applied) {
    setSeen(applied);
    setAsked(applied);
    // The address follows a moment later, and the user goes on typing. Only a change from
    // outside replaces the text, for example the back button or "remove all filters".
    if (applied !== asked) {
      setChoice(read?.choice ?? (choice.mode === 'similar' ? nothing : { ...choice, value: '', test: 'is' }));
    }
  }

  const send = (next: TextChoice, isTyping: boolean) => {
    // Enter has already sent this text, also if it is short.
    if (isTyping && written(next) === asked) return;
    const set = isReady(next) || !isTyping ? writeText(next) : {};
    const wanted = JSON.stringify(Object.entries(set));
    if (wanted === (isTyping ? asked : applied)) return;
    setAsked(wanted);
    onChange(read?.names ?? [], set, isTyping);
  };
  const isHere = useIsHere(path, false);
  // A document that the user has just opened comes before the text that was typed before.
  const sendLater = useEffectEvent(() => isHere() && send(choice, true));
  const isWaiting = choice.mode !== 'query' && !needsNoText(choice);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each key starts the time again
  useEffect(() => {
    if (!isWaiting) return;
    const timer = setTimeout(sendLater, patience);
    return () => clearTimeout(timer);
  }, [choice.value, isWaiting]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the page opens
  useEffect(() => {
    if (hasFocus) input.current?.focus({ preventScroll: true });
  }, []);

  const change = (next: TextChoice) => {
    setChoice(next);
    // Half a query is often wrong, so it waits for Enter. Until then, the old filter must not stay.
    send(next.mode === 'query' ? { ...next, value: '' } : next, false);
  };
  const setMode = (mode: TextMode) => {
    const isWords = (one: TextMode) => ['title', 'text', 'query'].includes(one);
    const keepsValue = isWords(mode) && isWords(choice.mode);
    change({ mode, test: 'is', value: mode === 'duplicates' ? 'true' : keepsValue ? choice.value : '' });
    if (mode !== 'duplicates') requestAnimationFrame(() => input.current?.focus());
  };

  const { Field: QueryField, load, onType, onLeave } = useQueryField(choice.mode === 'query', input);

  if (choice.mode === 'similar') {
    return <Similar id={Number(choice.value)} onRemove={() => change({ ...nothing })} />;
  }
  const { mode, value, test } = choice;
  const type = (next: string) => {
    setChoice({ ...choice, value: next });
    // Nothing is ever unclear about an empty field.
    if (!next) send({ ...choice, value: next }, false);
  };
  const onEscape = () => {
    if (value) change({ ...choice, value: '' });
    else input.current?.blur();
  };
  const isShort = value.trim().length > 0 && !isReady(choice) && written(choice) !== applied;
  return (
    <search className={styles.search}>
      <MenuOf
        aria-label={text('search-what')}
        onOpenChange={(isOpen) => isOpen && void load()}
        button={
          <ActionButton aria-label={text('search-what-is', { mode: text(modes[mode]) })}>
            <SearchIcon />
            <span className={styles.mode}>{text(modes[mode])}</span>
            <DownIcon />
          </ActionButton>
        }
      >
        <MenuPart
          title={text('search-what')}
          selectionMode="single"
          disallowEmptySelection
          selectedKeys={[mode]}
          onSelectionChange={(keys) => setMode(only(keys) as TextMode)}
        >
          {(Object.keys(modes) as (keyof typeof modes)[])
            .filter((one) => one === mode || hasMode(one))
            .map((one) => (
              <Action key={one} id={one}>
                {text(modes[one])}
              </Action>
            ))}
        </MenuPart>
      </MenuOf>
      {mode === 'serial' && (
        <MenuOf
          aria-label={text('serial-test')}
          button={
            <ActionButton aria-label={text('serial-test-is', { test: text(tests[test]) })}>
              <span>{text(tests[test])}</span>
              <DownIcon />
            </ActionButton>
          }
        >
          <MenuPart
            title={text('serial-test')}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={[test]}
            onSelectionChange={(keys) => change({ ...choice, test: only(keys) as SerialTest })}
          >
            {(Object.keys(tests) as SerialTest[]).map((one) => (
              <Action key={one} id={one}>
                {text(tests[one])}
              </Action>
            ))}
          </MenuPart>
        </MenuOf>
      )}
      {mode === 'duplicates' && (
        <MenuOf
          aria-label={text('search-duplicates')}
          button={
            <ActionButton>
              <span>{text(value === 'false' ? 'duplicates-without' : 'duplicates-with')}</span>
              <DownIcon />
            </ActionButton>
          }
        >
          <MenuPart
            title={text('search-duplicates')}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={[value]}
            onSelectionChange={(keys) => change({ ...choice, value: String(only(keys)) })}
          >
            <Action id="true">{text('duplicates-with')}</Action>
            <Action id="false">{text('duplicates-without')}</Action>
          </MenuPart>
        </MenuOf>
      )}
      {QueryField && (
        <QueryField
          input={input}
          label={text(modes[mode])}
          hintId={hintId}
          value={value}
          onChange={type}
          onSearch={() => send(choice, false)}
          onEscape={onEscape}
        />
      )}
      {!QueryField && !needsNoText(choice) && (
        <TextField
          className={styles.field ?? ''}
          aria-label={text(modes[mode])}
          aria-describedby={hintId}
          type={mode === 'serial' ? 'text' : 'search'}
          inputMode={mode === 'serial' ? 'numeric' : 'search'}
          value={value}
          onChange={(typed) => {
            onType();
            type(mode === 'serial' ? typed.replace(/\D/g, '').slice(0, 10) : typed);
          }}
          onBlur={onLeave}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === 'Enter') send(choice, false);
            if (event.key === 'Escape') onEscape();
          }}
        >
          <Input
            ref={input}
            onCompositionStart={onType}
            className={styles.input ?? ''}
            placeholder={text(mode === 'query' ? 'search-query-hint' : 'search-hint')}
            {...(value && { dir: 'auto' })}
          />
        </TextField>
      )}
      {(value || needsNoText(choice)) && (
        <IconButton
          label={text('remove-filter', { name: text(modes[mode]) })}
          icon={<CrossIcon />}
          onPress={() => {
            change({ ...nothing, mode: mode === 'duplicates' ? 'text' : mode });
            requestAnimationFrame(() => input.current?.focus());
          }}
        />
      )}
      <span id={hintId} role="status" className={isShort ? styles.hint : styles.unseen}>
        {isShort && text('search-short')}
      </span>
    </search>
  );
}

/** The list shows what is like one document. The user can only take this away. */
function Similar({ id, onRemove }: { id: number; onRemove: () => void }) {
  const { text } = useLanguage();
  const { data: root } = useQuery(documentRootQuery(id));
  const { data: titles } = useQuery(titlesQuery(root ? [root] : []));
  const name = root && titles?.get(root);
  const title = name === undefined ? `ID ${id}` : name || text('untitled', { id: String(root) });
  return (
    <search className={styles.search}>
      <span className={styles.similar} dir="auto">
        {text('similar-to', { title })}
      </span>
      <IconButton
        label={text('remove-filter', { name: text('similar-to', { title }) })}
        icon={<CrossIcon />}
        onPress={onRemove}
      />
    </search>
  );
}

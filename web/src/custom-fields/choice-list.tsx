import { useQuery } from '@tanstack/react-query';
import { type ClipboardEvent, useEffect, useRef, useState } from 'react';
import { FieldError, Input, TextField } from 'react-aria-components';
import { listState } from '../api/queries.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import fieldStyles from '../parts/fields.module.css';
import { CrossIcon, DownIcon, PlusIcon, UpIcon } from '../parts/icons.tsx';
import { Message } from '../parts/message.tsx';
import { Pager } from '../parts/pager.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './choice-list.module.css';
import { type ChoiceKey, idOf, onOnePage, pageOf, pagesFor, withChoice } from './definition.ts';
import type { DefinitionForm } from './use-definition.ts';

/** The control of a choice that gets the focus as soon as it is there. */
interface Wanted {
  key: ChoiceKey;
  part: 'name' | 'up' | 'down' | 'remove';
}

const linesOf = (pasted: string): string[] =>
  pasted
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean);

/** The choices of a selection, eight on each page. A new one opens the last page, so many can be typed in a row. */
export function ChoiceList({
  form,
  tries,
}: {
  form: DefinitionForm;
  /** How often the user has tried to save. After that, the list shows the first choice that is not right. */
  tries: number;
}) {
  const { text } = useLanguage();
  const { choices, problems } = form;
  const [page, setPage] = useState(1);
  const pages = pagesFor(choices.length);
  const present = Math.min(page, pages);
  const start = (present - 1) * onOnePage;

  const list = useRef<HTMLFieldSetElement>(null);
  const [wanted, setWanted] = useState<Wanted>();
  useEffect(() => {
    if (!wanted) return;
    const row = list.current?.querySelector(`[data-choice="${CSS.escape(wanted.key)}"]`);
    const control = row?.querySelector<HTMLElement>(
      wanted.part === 'name' ? 'input' : `[data-part="${wanted.part}"] button`,
    );
    if (!control) return;
    control.focus();
    setWanted(undefined);
  }, [wanted]);

  const [seenTries, setSeenTries] = useState(tries);
  if (tries !== seenTries) {
    setSeenTries(tries);
    const first = choices.findIndex(({ key }) => problems.has(key));
    const { [first]: wrong } = choices;
    if (wrong) {
      setPage(pageOf(first));
      setWanted({ key: wrong.key, part: 'name' });
    }
  }

  const add = (labels: readonly string[]) => {
    const last = choices.at(-1);
    // Nobody needs two empty ones.
    if (labels.join('') === '' && last && !last.label.trim() && !form.isStored(last.key)) {
      setPage(pages);
      return setWanted({ key: last.key, part: 'name' });
    }
    const key = form.add(labels);
    setPage(pageOf(choices.length + labels.length - 1));
    setWanted({ key, part: 'name' });
  };
  /** Several lines are several choices. */
  const paste = (event: ClipboardEvent, key: ChoiceKey, label: string) => {
    const lines = linesOf(event.clipboardData.getData('text/plain'));
    if (lines.length < 2) return;
    event.preventDefault();
    const [first = '', ...others] = lines;
    if (label.trim()) return add(lines);
    form.change(key, first);
    add(others);
  };

  const [moved, setMoved] = useState<{ title: string; position: number }>();
  const move = (index: number, by: -1 | 1) => {
    const { [index]: choice } = choices;
    if (!choice) return;
    form.move(choice.key, index + by);
    setMoved({ title: nameOf(index), position: index + by + 1 });
    setPage(pageOf(index + by));
    setWanted({ key: choice.key, part: by < 0 ? 'up' : 'down' });
  };
  /** Two choices can have the same name until the save, and the buttons of both need another one. */
  const nameOf = (index: number) => {
    const number = text('choice-number', { number: index + 1 });
    const name = choices[index]?.label.trim();
    if (!name) return number;
    const isDouble = choices.filter(({ label }) => label.trim() === name).length > 1;
    return isDouble ? `${name} (${number})` : name;
  };

  /** The stored choice whose documents would lose their value. */
  const [asked, setAsked] = useState<ChoiceKey>();
  const addButton = useRef<HTMLDivElement>(null);
  const remove = (key: ChoiceKey) => {
    const index = choices.findIndex((choice) => choice.key === key);
    const next = choices[index + 1] ?? choices[index - 1];
    setAsked(undefined);
    form.remove(key);
    if (next) setWanted({ key: next.key, part: 'name' });
    else addButton.current?.querySelector('button')?.focus();
  };

  return (
    <fieldset ref={list} className={styles.choices}>
      <legend className={fieldStyles.label}>{text('field-options')}</legend>
      {choices.length > 0 && (
        <ol className={styles.list} start={start + 1}>
          {choices.slice(start, start + onOnePage).map(({ key, label }, place) => {
            const index = start + place;
            const problem = problems.get(key);
            return (
              <li key={key} data-choice={key} className={styles.row}>
                <TextField
                  aria-label={text('choice-number', { number: index + 1 })}
                  className={styles.name}
                  value={label}
                  onChange={(next) => form.change(key, next)}
                  isInvalid={problem !== undefined}
                  onKeyDown={(event) => {
                    // Enter also ends a word of an input method, for example in Japanese.
                    if (event.key !== 'Enter' || !label.trim() || event.nativeEvent.isComposing)
                      return event.continuePropagation();
                    // Enter would save the form. Here, it is the way to the next choice.
                    event.preventDefault();
                    add(['']);
                  }}
                  onPaste={(event) => paste(event, key, label)}
                >
                  <div className={fieldStyles.input}>
                    <Input autoComplete="off" {...(label && { dir: 'auto' })} />
                  </div>
                  <FieldError className={fieldStyles.error}>
                    {problem && text(problem === 'empty' ? 'choice-empty' : 'choice-double')}
                  </FieldError>
                </TextField>
                <span data-part="up">
                  <IconButton
                    label={text('order-up', { title: nameOf(index) })}
                    icon={<UpIcon />}
                    isDisabled={index === 0}
                    onPress={() => move(index, -1)}
                  />
                </span>
                <span data-part="down">
                  <IconButton
                    label={text('order-down', { title: nameOf(index) })}
                    icon={<DownIcon />}
                    isDisabled={index === choices.length - 1}
                    onPress={() => move(index, 1)}
                  />
                </span>
                <span data-part="remove">
                  <IconButton
                    label={text('choice-remove', { name: nameOf(index) })}
                    icon={<CrossIcon />}
                    onPress={() => {
                      if (form.isStored(key)) setAsked(key);
                      else remove(key);
                    }}
                  />
                </span>
                {asked === key && (
                  <Question
                    field={form.field?.id}
                    choice={key}
                    name={nameOf(index)}
                    onRemove={() => remove(key)}
                    onKeep={() => {
                      setAsked(undefined);
                      setWanted({ key, part: 'remove' });
                    }}
                  />
                )}
              </li>
            );
          })}
        </ol>
      )}
      <div ref={addButton} className={styles.end}>
        <ActionButton onPress={() => add([''])}>
          <PlusIcon />
          {text('choice-add')}
        </ActionButton>
        <Pager page={present} pages={pages} onPage={setPage} />
      </div>
      <p className={styles.unseen} role="status">
        {moved && text('order-moved', { ...moved, count: choices.length })}
      </p>
    </fieldset>
  );
}

/**
 * Asks before a stored choice goes away. The question has the focus itself, so one Enter too much removes nothing.
 * It stands in its row and not in a dialog of its own, and Escape closes only the question.
 */
function Question({
  field,
  choice,
  name,
  onRemove,
  onKeep,
}: {
  field: number | undefined;
  choice: ChoiceKey;
  name: string;
  onRemove: () => void;
  onKeep: () => void;
}) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => place.current?.focus(), []);
  // The server can have a choice without an ID here: no answer came to the save that added it.
  const id = idOf(choice);
  const documents = useQuery({
    queryKey: ['documents', 'with-choice', field, id],
    queryFn: () => listState({ custom_field_query: withChoice(field ?? 0, id ?? '') }),
    enabled: field !== undefined && id !== undefined,
    retry: false,
    gcTime: 0,
  });
  const words = () => {
    // The question is right without the number too, and nobody has to wait for it.
    if (!documents.data) return text('choice-ask-reason', { name });
    const { count } = documents.data;
    return text(user.is_superuser ? 'choice-ask-count' : 'choice-ask-least', { name, count });
  };
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for fields, and this has only buttons
    <div
      ref={place}
      role="group"
      aria-label={text('choice-ask')}
      tabIndex={-1}
      className={styles.question}
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return;
        event.stopPropagation();
        onKeep();
      }}
    >
      <Message
        kind="info"
        actions={
          <>
            <ActionButton onPress={onRemove}>{text('choice-ask-confirm')}</ActionButton>
            <ActionButton onPress={onKeep}>{text('choice-ask-keep')}</ActionButton>
          </>
        }
      >
        {words()}
      </Message>
    </div>
  );
}

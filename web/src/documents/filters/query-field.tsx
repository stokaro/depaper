import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { type KeyboardEvent, type RefObject, useContext, useEffect, useEffectEvent, useState } from 'react';
import { ComboBox, ComboBoxStateContext, Input, Label } from 'react-aria-components';
import { wordsQuery } from '../../api/queries.ts';
import { Choices } from '../../parts/choice-fields.tsx';
import { useLanguage } from '../../text/language.tsx';
import { isLonger, lastWord, wordToAsk } from './last-word.ts';
import styles from './text-filter.module.css';

/** Milliseconds after the last key, until the server gets a question. */
const patience = 150;

/** Words of the documents that begin like the last one of the text, the most frequent first. */
function useWords(text: string, isTyping: boolean): string[] {
  const word = isTyping ? wordToAsk(text) : '';
  const [asked, setAsked] = useState('');
  useEffect(() => {
    const timer = setTimeout(() => setAsked(word), word ? patience : 0);
    return () => clearTimeout(timer);
  }, [word]);
  const { data, isPlaceholderData } = useQuery({
    ...wordsQuery(asked),
    enabled: asked !== '',
    placeholderData: keepPreviousData,
  });
  // Until the next answer is there, the last one has the words that still fit.
  const isCurrent = asked === word && !isPlaceholderData;
  return word && data ? data.filter((one) => isLonger(one, word, isCurrent)) : [];
}

interface QueryFieldProps {
  input: RefObject<HTMLInputElement | null>;
  label: string;
  hintId: string;
  value: string;
  onChange: (value: string) => void;
  /** Enter, when it does not pick a word. */
  onSearch: () => void;
  /** Escape, when no list is open. */
  onEscape: () => void;
}

/** The text field for the query language. While the user types, it offers whole words of the documents. */
export function QueryField({ input, label, hintId, value, onChange, onSearch, onEscape }: QueryFieldProps) {
  const [isTyping, setIsTyping] = useState(false);
  const words = useWords(value, isTyping);
  const before = value.slice(0, value.length - lastWord(value).length);
  return (
    <ComboBox
      className={styles.field ?? ''}
      aria-describedby={hintId}
      items={words.map((name) => ({ id: name, name }))}
      // A word only goes into the text. Nothing is ever chosen here.
      value={null}
      onChange={(word) => {
        if (word === null) return;
        setIsTyping(false);
        onChange(before + word);
      }}
      inputValue={value}
      onInputChange={(typed) => {
        // Somebody who repairs the middle of a query does not need the end of its last word.
        setIsTyping(input.current?.selectionStart === typed.length);
        onChange(typed);
      }}
      allowsCustomValue
      onBlur={() => setIsTyping(false)}
    >
      <Label className={styles.unseen ?? ''}>{label}</Label>
      <QueryInput
        input={input}
        isEmpty={!value}
        words={words}
        onStop={() => setIsTyping(false)}
        onSearch={onSearch}
        onEscape={onEscape}
      />
      <Choices fullName={({ name }) => before + name} />
    </ComboBox>
  );
}

function QueryInput({
  input,
  isEmpty,
  words,
  onStop,
  onSearch,
  onEscape,
}: Pick<QueryFieldProps, 'input' | 'onSearch' | 'onEscape'> & {
  isEmpty: boolean;
  words: string[];
  onStop: () => void;
}) {
  const { text } = useLanguage();
  const state = useContext(ComboBoxStateContext);
  // React Aria opens the list when the text changes, and the words arrive later.
  const open = useEffectEvent(() => state?.isFocused && !state.isOpen && state.open(null, 'input'));
  const hasWords = words.length > 0;
  useEffect(() => {
    if (hasWords) open();
  }, [hasWords]);

  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return;
    const isOpen = !!state?.isOpen;
    if (event.key === 'Enter') {
      // React Aria picks the word.
      if (isOpen && state.selectionManager.focusedKey !== null) return;
      onStop();
      onSearch();
    }
    if (event.key === 'Escape') {
      onStop();
      // This Escape is only for the list. Safari would also leave the full screen.
      if (isOpen) event.preventDefault();
      else onEscape();
    }
  };
  return (
    <Input
      ref={input}
      // Without the type "search", because such a field may not have the role of this one.
      inputMode="search"
      enterKeyHint="search"
      className={styles.input ?? ''}
      placeholder={text('search-query-hint')}
      onKeyDownCapture={press}
      {...(!isEmpty && { dir: 'auto' })}
    />
  );
}

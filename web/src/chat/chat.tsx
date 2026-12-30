import { useEffect, useRef, useState } from 'react';
import { VisuallyHidden } from 'react-aria-components';
import { Link, useLocation } from 'react-router';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { Markdown } from '../parts/markdown.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './chat.module.css';
import type { Source } from './read-answer.ts';
import { askDocuments } from './request.ts';

interface Turn {
  key: number;
  question: string;
  answer: string;
  sources: Source[];
  status: 'waiting' | 'slow' | 'writing' | 'stopped' | 'failed' | 'done';
}

function Sources({ sources, close }: { sources: Source[]; close: () => void }) {
  const { text } = useLanguage();
  const [all, show] = useState(false);
  if (!sources.length) return null;
  return (
    <div className={styles.sources}>
      <h3>{text('chat-sources')}</h3>
      <ul>
        {(all ? sources : sources.slice(0, 2)).map(({ id, title }) => (
          <li key={id}>
            <Link to={`/documents/${id}/details`} onClick={close}>
              <bdi>{title || text('chat-unnamed', { id })}</bdi>
            </Link>
          </li>
        ))}
      </ul>
      {sources.length > 2 && (
        <ActionButton aria-expanded={all} onPress={() => show(!all)}>
          {text(all ? 'chat-less' : 'chat-more')}
        </ActionButton>
      )}
    </div>
  );
}

function Exchange({ turn, close }: { turn: Turn; close: () => void }) {
  const { text } = useLanguage();
  const { status, answer, question, sources } = turn;
  return (
    <li className={styles.turn}>
      <p className={styles.question} dir="auto">
        {question}
      </p>
      {status === 'writing' ? (
        <p className={styles.writing} dir="auto">
          {answer}
        </p>
      ) : (
        answer && <Markdown text={answer} level={2} />
      )}
      {(status === 'waiting' || status === 'slow') && (
        <p role="status">{text(status === 'slow' ? 'chat-long' : 'chat-pending')}</p>
      )}
      {status === 'failed' && (
        <p role="alert" className={styles.problem}>
          {text('chat-failed')}
        </p>
      )}
      {status === 'stopped' && <p role="status">{text('chat-stopped')}</p>}
      <Sources sources={sources} close={close} />
    </li>
  );
}

export function Chat({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const { pathname } = useLocation();
  const id = Number(/^\/documents\/(\d+)(?:\/|$)/.exec(pathname)?.[1]) || undefined;
  const [turns, setTurns] = useState<Turn[]>([]);
  const [draft, setDraft] = useState('');
  const input = useRef<HTMLFormElement>(null);
  const history = useRef<HTMLOListElement>(null);
  const active = useRef<AbortController | null>(null);
  const key = useRef(0);
  const last = turns.at(-1);
  const busy = last?.status === 'waiting' || last?.status === 'slow' || last?.status === 'writing';
  const question = draft.trim();
  const long = Array.from(question).length > 4000;
  const focus = () => input.current?.querySelector('input')?.focus();

  useEffect(() => () => active.current?.abort(), []);
  useEffect(() => {
    const list = history.current;
    if (list && last && isOpen) list.scrollTop = list.scrollHeight;
  }, [last, isOpen]);

  const stop = () => {
    if (!active.current) return;
    active.current.abort();
    active.current = null;
    setTurns((rows) => rows.map((row) => (row === rows.at(-1) ? { ...row, status: 'stopped' } : row)));
    focus();
  };
  const close = () => {
    stop();
    onClose();
  };
  const send = async () => {
    if (!question || long || active.current) return;
    const controller = new AbortController();
    active.current = controller;
    const turn: Turn = {
      key: ++key.current,
      question,
      answer: '',
      sources: [],
      status: 'waiting',
    };
    setDraft('');
    setTurns((rows) => [...rows, turn]);
    focus();
    const update = (change: (row: Turn) => Turn) => {
      setTurns((rows) => rows.map((row) => (row.key === turn.key ? change(row) : row)));
    };
    const timer = setTimeout(
      () => update((row) => (row.status === 'waiting' ? { ...row, status: 'slow' } : row)),
      8000,
    );
    try {
      const sources = await askDocuments(question, id, controller.signal, (part) => {
        if (!controller.signal.aborted)
          update((row) => ({ ...row, answer: row.answer + part, status: 'writing' }));
      });
      if (!controller.signal.aborted) update((row) => ({ ...row, status: 'done', sources }));
    } catch {
      if (!controller.signal.aborted) {
        controller.abort();
        update((row) => ({ ...row, status: 'failed' }));
      }
    } finally {
      clearTimeout(timer);
      if (active.current === controller) active.current = null;
    }
  };

  return (
    <Dialog
      isOpen={isOpen}
      isForm
      onClose={close}
      title={text('chat-title')}
      actions={
        <>
          {busy ? (
            <ActionButton main onPress={stop}>
              {text('chat-stop')}
            </ActionButton>
          ) : (
            <ActionButton main isDisabled={!question || long} onPress={() => void send()}>
              {text('chat-send')}
            </ActionButton>
          )}
          {!!turns.length && (
            <ActionButton
              onPress={() => {
                stop();
                setTurns([]);
                setDraft('');
                focus();
              }}
            >
              {text('chat-clear')}
            </ActionButton>
          )}
          <ActionButton onPress={close}>{text('close')}</ActionButton>
        </>
      }
    >
      <div className={styles.context}>
        <p className={styles.scope}>{text(id ? 'chat-one' : 'chat-all')}</p>
        <p>{text('chat-notice')}</p>
      </div>
      {!!turns.length && (
        <ol className={styles.history} ref={history}>
          {turns.map((turn) => (
            <Exchange key={turn.key} turn={turn} close={close} />
          ))}
        </ol>
      )}
      <VisuallyHidden>
        <span role="status" aria-atomic="true">
          {last?.status === 'done' ? last.answer : ''}
        </span>
      </VisuallyHidden>
      <form
        ref={input}
        onSubmit={(event) => event.preventDefault()}
        onKeyDownCapture={(event) => {
          if (event.key === 'Enter' && !event.nativeEvent.isComposing && event.nativeEvent.keyCode !== 229) {
            event.preventDefault();
            void send();
          }
        }}
      >
        <TextInputField
          autoFocus
          label={text('chat-question')}
          value={draft}
          onChange={setDraft}
          hint={text('chat-independent')}
          error={long ? text('chat-limit') : undefined}
        />
      </form>
    </Dialog>
  );
}

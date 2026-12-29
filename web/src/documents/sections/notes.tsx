import { useMutation } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { ToggleButton, ToggleButtonGroup } from 'react-aria-components';
import { api, body } from '../../api/client.ts';
import { nameOfUser } from '../../api/user-names.ts';
import { useKeys } from '../../keys/use-keys.ts';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { GrowingTextField } from '../../parts/fields.tsx';
import { useFocusStays } from '../../parts/focus.ts';
import { TrashIcon } from '../../parts/icons.tsx';
import { Markdown } from '../../parts/markdown.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { RemovalQuestion } from '../../parts/removal-question.tsx';
import { useLanguage } from '../../text/language.tsx';
import { useFormats } from '../../text/use-formats.ts';
import type { Note, Notes } from '../use-notes.ts';
import { shorten } from './history-lines.ts';
import styles from './section.module.css';

export interface NotesSectionProps {
  id: number;
  notes: Notes;
}

/** The place of the keyboard in each note. A link in a note must not get the focus when another note goes away. */
const deleteButtons = 'header > button:last-child';

/** What people have written about the document. The newest note comes first, right below the field. */
export function NotesSection({ id, notes }: NotesSectionProps) {
  const { text } = useLanguage();
  const formats = useFormats();
  const list = useFocusStays(deleteButtons);
  const [asked, setAsked] = useState<Note>();
  const place = useRef(0);
  const shown = notes.notes.toReversed();
  /** The note is gone with its button. The next one is where the keyboard goes on. */
  const focusNext = () => {
    const left = [...(list.ref.current?.querySelectorAll<HTMLElement>(deleteButtons) ?? [])];
    (left[Math.min(place.current, left.length - 1)] ?? list.ref.current)?.focus();
  };
  const ask = (note: Note, index: number) => {
    place.current = index;
    setAsked(note);
  };
  return (
    <section className={styles.section} aria-label={text('section-notes')}>
      {/* Whoever loses the right while they write keeps the text, and can copy it. */}
      {(notes.mayAdd || notes.hasDraft) && <NewNote notes={notes} />}
      {notes.notes.length === 0 && <p className={styles.soft}>{text('notes-none')}</p>}
      <section {...list}>
        <ol className={styles.list}>
          {shown.map((note, index) => (
            <li key={note.id} className={styles.entry} data-note={note.id}>
              <header className={styles.head}>
                <Author note={note} />
                <time className={styles.soft} dateTime={note.created}>
                  {formats.time(note.created)}
                </time>
                {notes.mayDelete && (
                  <IconButton
                    label={text('note-delete-one', { text: shorten(note.note, 40) })}
                    icon={<TrashIcon />}
                    onPress={() => ask(note, index)}
                  />
                )}
              </header>
              <NoteText note={note} />
            </li>
          ))}
        </ol>
      </section>
      <Deletion
        id={id}
        note={notes.mayDelete ? asked : undefined}
        notes={notes}
        onClose={() => setAsked(undefined)}
        onFocusLost={focusNext}
      />
    </section>
  );
}

function Author({ note: { user } }: { note: Note }) {
  const { text } = useLanguage();
  if (!user) return <span className={styles.soft}>{text('person-unknown')}</span>;
  return <bdi className={styles.name}>{nameOfUser(user)}</bdi>;
}

/** Longer notes show how they begin. A browser needs seconds for a very long one. */
const longest = 4000;

function NoteText({ note: { note, format } }: { note: Note }) {
  const { text } = useLanguage();
  const [isWhole, setWhole] = useState(false);
  const isLong = note.length > longest;
  const shown = isLong && !isWhole ? `${note.slice(0, longest).replace(/\s+\S*$/, '')} …` : note;
  return (
    <>
      {format === 'markdown' ? (
        <Markdown text={shown} level={2} />
      ) : (
        <p className={styles.typed} dir="auto">
          {shown}
        </p>
      )}
      {isLong && (
        <ActionButton aria-expanded={isWhole} onPress={() => setWhole(!isWhole)}>
          {text(isWhole ? 'note-less' : 'note-more')}
        </ActionButton>
      )}
    </>
  );
}

function NewNote({ notes }: { notes: Notes }) {
  const { text } = useLanguage();
  const [isPreview, setPreview] = useState(false);
  // The button goes away with the right, often right after somebody has pressed it.
  const area = useFocusStays('textarea, button');
  const add = () => {
    if (!notes.hasDraft) return;
    notes.add();
    setPreview(false);
  };
  useKeys(text('keys-document'), [notes.mayAdd && { key: 'Mod+Enter', meaning: text('note-add'), run: add }]);
  return (
    <section {...area} className={styles.new}>
      <ToggleButtonGroup
        aria-label={text('note-new')}
        className={styles.modes ?? ''}
        selectionMode="single"
        disallowEmptySelection
        selectedKeys={[isPreview ? 'preview' : 'write']}
        onSelectionChange={(keys) => setPreview(keys.has('preview'))}
      >
        <ToggleButton id="write">{text('note-write')}</ToggleButton>
        <ToggleButton id="preview">{text('section-preview')}</ToggleButton>
      </ToggleButtonGroup>
      {isPreview ? (
        <div className={styles.preview}>
          {notes.hasDraft ? (
            <Markdown text={notes.draft} level={2} />
          ) : (
            <p className={styles.soft}>{text('note-preview-empty')}</p>
          )}
        </div>
      ) : (
        <GrowingTextField
          label={text('note-new')}
          value={notes.draft}
          onChange={notes.setDraft}
          hint={notes.mayAdd ? text('note-hint') : undefined}
          // A text that comes during the request would be neither in this note nor in the next one.
          isReadOnly={notes.isAdding || !notes.mayAdd}
        />
      )}
      {notes.isUnanswered && (
        <Message
          kind="alarm"
          actions={<ActionButton onPress={() => void notes.load()}>{text('note-look')}</ActionButton>}
        >
          {text('note-unanswered')}
        </Message>
      )}
      {notes.mayAdd ? (
        <>
          {notes.error && <Failure error={notes.error}>{text('note-kept')}</Failure>}
          <ActionButton main isDisabled={!notes.hasDraft || notes.isAdding} onPress={add}>
            {text('note-add')}
          </ActionButton>
        </>
      ) : (
        <Message kind="info">{text('note-not-allowed')}</Message>
      )}
    </section>
  );
}

function Deletion({
  id,
  note,
  notes,
  onClose,
  onFocusLost,
}: {
  id: number;
  note: Note | undefined;
  notes: Notes;
  onClose: () => void;
  onFocusLost: () => void;
}) {
  const { text } = useLanguage();
  const deletion = useMutation({
    mutationFn: async (note: number) => {
      const params = { path: { id }, query: { id: note } };
      return body(await api.DELETE('/api/documents/{id}/notes/', { params }));
    },
    onSuccess: (next) => {
      notes.take(next);
      onClose();
    },
    // Somebody else can have been faster.
    onError: () => void notes.load(),
  });
  const close = () => {
    deletion.reset();
    onClose();
  };
  // The dialog keeps its text while it disappears.
  const [last, setLast] = useState(note);
  if (note && note !== last) setLast(note);
  return (
    <RemovalQuestion
      title={text('note-delete-title')}
      confirm={text('note-delete')}
      // It closes when the note is gone, also if somebody else was faster.
      isOpen={notes.notes.some(({ id: known }) => known === note?.id)}
      isBusy={deletion.isPending}
      // The error of an earlier question says nothing about this one.
      error={deletion.variables === note?.id ? deletion.error : null}
      onConfirm={() => note && deletion.mutate(note.id)}
      onClose={close}
      onFocusLost={onFocusLost}
    >
      <p>
        {last?.user
          ? text('note-delete-reason', { name: nameOfUser(last.user) })
          : text('note-delete-reason-unknown')}
      </p>
    </RemovalQuestion>
  );
}

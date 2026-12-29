import { type RefObject, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import {
  Button,
  Group,
  Input,
  Label,
  ListBox,
  ListBoxItem,
  NumberField,
  Popover,
  SearchField,
  Select,
  SelectValue,
  Toolbar,
} from 'react-aria-components';
import { CrossIcon, DownIcon, MinusIcon, PlusIcon, SearchIcon, UpIcon } from '../parts/icons.tsx';
import { useNarrow } from '../parts/media.ts';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { ChangedFile, numberOf, type Place, type StoredFile } from './file.ts';
import { FileFailure, Locked, Waiting } from './file-message.tsx';
import { PasswordForm } from './password-form.tsx';
import { keepPassword, passwordOf, useKeptPassword } from './passwords.ts';
import { openPdf, type PdfPages, type PdfState, type Zoom } from './pdf-pages.ts';
import styles from './viewer.module.css';
import { nextZoom, zoomSteps } from './zoom.ts';

const closed: PdfState = { pages: 0, page: 1, matches: null };

interface Props {
  file: StoredFile;
  /** The PDF itself, if it is not the file that the server has. */
  content?: Uint8Array<ArrayBuffer>;
  /** They are marked from the start, each one for itself. */
  words: string[];
  /** Only the pages, for a small window beside something else. */
  isSmall: boolean;
  isPaused?: boolean;
  place?: RefObject<Place> | undefined;
}

/** Shows all pages of a PDF below each other, with selectable text, zoom, page number and search. */
export default function PdfViewer({ file, content, words, isSmall, place, isPaused = false }: Props) {
  const { text } = useLanguage();
  const { number } = useFormats();
  const id = numberOf(file);
  const container = useRef<HTMLDivElement>(null);
  const pdf = useRef<PdfPages>(null);
  const [state, setState] = useState(closed);
  const [isShown, setShown] = useState(false);
  const [error, setError] = useState<Error>();
  const [question, setQuestion] = useState<{ isWrong: boolean; answer: (password: string) => void }>();
  const [zoom, setZoom] = useState<Zoom>(usePreference('document_details.pdf_viewer_zoom_setting'));
  // Until somebody types, the words of the list are searched. A typed text is one phrase.
  const [typed, setTyped] = useState<string>();
  const query = typed ?? words;
  // A new one opens the file again, at the page where the user was.
  const [opening, setOpening] = useState(() => ({
    page: place?.current.id === file.id ? place.current.page : 1,
  }));

  const open = useEffectEvent((area: HTMLDivElement) => {
    let given = passwordOf(id);
    const page = place?.current.id === file.id ? place.current.page : opening.page;
    setState({ ...closed, page });
    setShown(false);
    setError(undefined);
    setQuestion(undefined);
    return openPdf({
      container: area,
      source: content ?? file,
      password: given,
      isSparing: isSmall,
      start: { page, zoom: isSmall ? 'page-width' : zoom, query },
      pageName: (page) => text('page-number', { page }),
      onChange: (change) => {
        setState((current) => ({ ...current, ...change }));
        if (place && change.page) place.current = { id: file.id, page: change.page };
        if (!change.pages || given === undefined) return;
        keepPassword(id, given);
        setQuestion(undefined);
      },
      onShown: () => setShown(true),
      onQuestion: (answer, isWrong) => {
        keepPassword(id, undefined);
        let isAnswered = false;
        const next = (password: string) => {
          if (isAnswered) return;
          isAnswered = true;
          given = password;
          answer(password);
        };
        setQuestion({ isWrong, answer: next });
      },
      onFailure: (reason) => {
        setError(reason);
        setQuestion(undefined);
      },
    });
  });
  // Closing the viewer removes its canvases. Pause requests first and keep the pages
  // in place until the user can load the file again or leaves this view.
  useLayoutEffect(() => {
    if (isPaused) {
      pdf.current?.pause();
      return;
    }
    if (!container.current || !opening) return;
    pdf.current?.close();
    pdf.current = open(container.current);
  }, [opening, isPaused]);
  useLayoutEffect(
    () => () => {
      pdf.current?.close();
      pdf.current = null;
    },
    [],
  );

  // The pages before and after the change do not belong together.
  const isOtherFile = error instanceof ChangedFile;
  const openAgain = useEffectEvent(() => setOpening({ page: state.page }));
  useEffect(() => {
    if (isOtherFile) openAgain();
  }, [isOtherFile]);

  // The user has just typed the password for the printer.
  const isPhone = useNarrow('phone');
  const [isFinding, setFinding] = useState(false);
  const kept = useKeptPassword(id);
  const wasAskedHere = useRef(false);
  const answerHere = (password: string) => {
    wasAskedHere.current = true;
    question?.answer(password);
  };
  const takeOver = useEffectEvent((password: string) => {
    wasAskedHere.current = false;
    question?.answer(password);
  });
  useEffect(() => {
    if (kept !== undefined) takeOver(kept);
  }, [kept]);

  // The form for the password is gone, and the keyboard goes on with the pages.
  const isAsked = !!question;
  useEffect(() => {
    if (!isAsked) return;
    return () => {
      if (wasAskedHere.current) container.current?.focus();
    };
  }, [isAsked]);

  // The filter of the list has changed while the file is open.
  const search = useEffectEvent((_words: string) => {
    if (state.pages && typed === undefined) pdf.current?.find(words, 'first');
  });
  const wordList = words.join('\n');
  useEffect(() => search(wordList), [wordList]);

  const changeZoom = (next: Zoom) => {
    setZoom(next);
    pdf.current?.zoom(next);
  };
  const step = (direction: 1 | -1) => {
    const page = container.current?.querySelector<HTMLElement>('.page');
    changeZoom(nextZoom(Number(page?.style.getPropertyValue('--scale-factor')) * 75 || 100, direction));
  };
  const zoomName = (value: Zoom) => {
    if (value === 'page-width') return text('zoom-page-width');
    if (value === 'page-fit') return text('zoom-page-fit');
    return number(Number(value), { style: 'percent' });
  };
  const zooms: Zoom[] = ['page-width', 'page-fit', ...zoomSteps.map((percent): Zoom => `${percent / 100}`)];

  const retry = () => {
    if (pdf.current?.goOn()) setError(undefined);
    else setOpening({ page: state.page });
  };
  const failure = error && !isOtherFile && (
    <div className={styles.message}>
      <FileFailure file={file} error={error} isPartly={!!state.pages} onRetry={retry} />
    </div>
  );
  const isEmpty = !state.pages;
  // On a phone, the page of the document needs the place more than the field for the search.
  const showsFind = !isPhone || isFinding || !!(typed ?? words.join(' '));
  const closeFind = () => {
    setTyped('');
    pdf.current?.find('', 'first');
    setFinding(false);
  };
  return (
    <>
      {!isSmall && !isPaused && (
        <Toolbar aria-label={text('viewer-tools')} className={styles.tools}>
          <NumberField
            className={styles.group}
            value={state.page}
            onChange={(page) => pdf.current?.goTo(page)}
            minValue={1}
            maxValue={state.pages || opening.page}
            // The file can open again while somebody types here. A disabled field would lose the focus and the number.
            isReadOnly={!state.pages}
          >
            <Label>{text('page')}</Label>
            <Input className={styles.number} />
            {state.pages > 0 && <span>{text('page-of', { count: state.pages })}</span>}
          </NumberField>
          <Group className={`${styles.group} ${styles.sizes}`} aria-label={text('zoom')}>
            <Button className={styles.tool} aria-label={text('zoom-out')} onPress={() => step(-1)}>
              <MinusIcon />
            </Button>
            <Select value={zoom} onChange={(value) => changeZoom(value as Zoom)}>
              <Label className={styles.unseen}>{text('zoom')}</Label>
              <Button className={`${styles.tool} ${styles.zoom}`}>
                <SelectValue>{zoomName(zoom)}</SelectValue>
                <DownIcon />
              </Button>
              <Popover className={styles.popover}>
                <ListBox items={zooms.map((id) => ({ id, name: zoomName(id) }))}>
                  {({ name }) => <ListBoxItem className={styles.choice}>{name}</ListBoxItem>}
                </ListBox>
              </Popover>
            </Select>
            <Button className={styles.tool} aria-label={text('zoom-in')} onPress={() => step(1)}>
              <PlusIcon />
            </Button>
          </Group>
          {!showsFind && (
            <Button
              autoFocus={typed === ''}
              className={styles.tool}
              aria-label={text('find')}
              onPress={() => setFinding(true)}
            >
              <SearchIcon />
            </Button>
          )}
          {showsFind && (
            <SearchField
              className={`${styles.group} ${styles.find}`}
              aria-label={text('find')}
              // Only the button above opens it on a phone, so the keyboard is wanted.
              autoFocus={isFinding}
              value={typed ?? words.join(' ')}
              onChange={(next) => {
                setTyped(next);
                pdf.current?.find(next, 'first');
              }}
              onSubmit={() => pdf.current?.find(query, 'next')}
            >
              <Input
                className={styles.search}
                placeholder={text('find')}
                onKeyDownCapture={(event) => {
                  if (!isPhone || event.key !== 'Escape' || event.nativeEvent.isComposing) return;
                  event.preventDefault();
                  event.stopPropagation();
                  closeFind();
                }}
              />
              {state.matches && (
                <>
                  <span role="status">{text('find-result', state.matches)}</span>
                  <Button
                    slot={null}
                    className={styles.tool}
                    aria-label={text('find-previous')}
                    onPress={() => pdf.current?.find(query, 'previous')}
                  >
                    <UpIcon />
                  </Button>
                  <Button
                    slot={null}
                    className={styles.tool}
                    aria-label={text('find-next')}
                    onPress={() => pdf.current?.find(query, 'next')}
                  >
                    <DownIcon />
                  </Button>
                </>
              )}
              {isPhone && (
                <Button slot={null} className={styles.tool} aria-label={text('close')} onPress={closeFind}>
                  <CrossIcon />
                </Button>
              )}
            </SearchField>
          )}
        </Toolbar>
      )}
      {!isPaused && !isEmpty && failure}
      <div className={styles.desk}>
        {/* biome-ignore lint/a11y/useSemanticElements: PDF.js accepts only a div as scroll area */}
        <div
          ref={container}
          className={`${styles.pages} ${isEmpty ? styles.empty : ''}`}
          role="group"
          aria-label={text('viewer')}
          // The keyboard must reach the scroll area. The small window belongs to a control that has the focus.
          {...(!isSmall && { tabIndex: 0 })}
        >
          <div className="pdfViewer" />
        </div>
        {!isPaused && isEmpty && failure}
        {!isPaused && question && !error && (
          <div className={styles.message}>
            {isSmall ? <Locked /> : <PasswordForm question={question} onAnswer={answerHere} />}
          </div>
        )}
        {!isPaused && !isShown && !error && !question && <Waiting file={file} />}
      </div>
    </>
  );
}

import { useEffect, useRef, useState } from 'react';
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
import { DownIcon, MinusIcon, PlusIcon, UpIcon } from '../parts/icons.tsx';
import { useLanguage } from '../text/language.tsx';
import { openPdf, type PdfPages, type PdfState, type Zoom } from './pdf-pages.ts';
import styles from './pdf-viewer.module.css';
import { nextZoom, zoomSteps } from './zoom.ts';

const closed: PdfState = { pages: 0, page: 1, matches: null };

/** Shows all pages of a PDF below each other, with selectable text, zoom, page number and search. */
export default function PdfViewer({ address }: { address: string }) {
  const { text, code } = useLanguage();
  const container = useRef<HTMLDivElement>(null);
  const pdf = useRef<PdfPages>(null);
  const [state, setState] = useState(closed);
  const [failed, setFailed] = useState(false);
  const [zoom, setZoom] = useState<Zoom>('page-width');
  const [words, setWords] = useState('');

  useEffect(() => {
    if (!container.current) return;
    setState(closed);
    setFailed(false);
    setZoom('page-width');
    const opened = openPdf({
      container: container.current,
      address,
      pageName: (page) => text('page-number', { page }),
      onChange: (change) => setState((current) => ({ ...current, ...change })),
      onFailure: () => setFailed(true),
    });
    pdf.current = opened;
    return () => opened.close();
  }, [address, text]);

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
    return new Intl.NumberFormat(code, { style: 'percent' }).format(Number(value));
  };
  const zooms: Zoom[] = ['page-width', 'page-fit', ...zoomSteps.map((percent): Zoom => `${percent / 100}`)];

  return (
    <section className={styles.viewer} aria-label={text('section-preview')}>
      <Toolbar aria-label={text('viewer-tools')} className={styles.tools}>
        <NumberField
          className={styles.group}
          value={state.page}
          onChange={(page) => pdf.current?.goTo(page)}
          minValue={1}
          maxValue={Math.max(state.pages, 1)}
          isDisabled={!state.pages}
        >
          <Label>{text('page')}</Label>
          <Input className={styles.number} />
          <span>{text('page-of', { count: state.pages })}</span>
        </NumberField>
        <Group className={styles.group} aria-label={text('zoom')}>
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
        <SearchField
          className={styles.group}
          aria-label={text('find')}
          value={words}
          onChange={(next) => {
            setWords(next);
            pdf.current?.find(next, 'first');
          }}
          onSubmit={() => pdf.current?.find(words, 'next')}
        >
          <Input className={styles.search} placeholder={text('find')} />
          {state.matches && (
            <>
              <span role="status">{text('find-result', state.matches)}</span>
              <Button
                slot={null}
                className={styles.tool}
                aria-label={text('find-previous')}
                onPress={() => pdf.current?.find(words, 'previous')}
              >
                <UpIcon />
              </Button>
              <Button
                slot={null}
                className={styles.tool}
                aria-label={text('find-next')}
                onPress={() => pdf.current?.find(words, 'next')}
              >
                <DownIcon />
              </Button>
            </>
          )}
        </SearchField>
      </Toolbar>
      <div className={styles.desk}>
        {failed && (
          <p role="alert" className={styles.failure}>
            {text('preview-failed')}
          </p>
        )}
        {/* biome-ignore lint/a11y/useSemanticElements: PDF.js accepts only a div as scroll area */}
        {/* biome-ignore lint/a11y/noNoninteractiveTabindex: the keyboard must reach the scroll area */}
        <div ref={container} className={styles.pages} role="group" aria-label={text('viewer')} tabIndex={0}>
          <div className="pdfViewer" />
        </div>
      </div>
    </section>
  );
}

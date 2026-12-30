import { type KeyboardEvent, type RefObject, useLayoutEffect, useRef, useState } from 'react';
import { Button, type PressEvent, Toolbar } from 'react-aria-components';
import { ActionButton } from '../parts/button.tsx';
import { Hint } from '../parts/hint.tsx';
import { DownIcon, PlusIcon, RestoreIcon } from '../parts/icons.tsx';
import { findLostFocus } from '../parts/lost-focus.ts';
import { Action, MenuOf, MenuPart } from '../parts/menu.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useLanguage } from '../text/language.tsx';
import { inputOf } from './line.tsx';
import styles from './suggestions.module.css';
import type { Source, SuggestionsState } from './use-suggestions.ts';

/** Something that the user can take into a field with one press. */
export interface Offer {
  key: string | number;
  name: string;
  /** With the names above it, for the menu. */
  fullName?: string;
  /** The value that made room for another offer. */
  isBefore?: boolean;
  take: () => void;
}

/** So many times the size of the letters is enough for the beginning of a name. Less says nothing. */
const leastWidth = 3;

/**
 * How many of the offers have a place in this line. The names are whole, but the first one can be shorter: its
 * beginning says more than a number.
 */
function useFitting(line: RefObject<HTMLElement | null>, count: number) {
  const [fitting, setFitting] = useState(count);
  const [isFirstCut, setFirstCut] = useState(false);
  useLayoutEffect(() => {
    const element = line.current;
    if (!element) return;
    const measure = () => {
      const offers = [...element.children] as HTMLElement[];
      const top = offers[0]?.offsetTop ?? 0;
      const isCut = (offer: HTMLElement) => {
        const name = offer.querySelector('span');
        return offer.offsetTop > top || (!!name && name.scrollWidth > name.clientWidth);
      };
      const cut = offers.findIndex(isCut);
      const first = offers[0]?.querySelector('span');
      const isLegible =
        !!first && first.clientWidth >= leastWidth * Number.parseFloat(getComputedStyle(first).fontSize);
      setFitting(cut < 0 ? offers.length : cut || Number(isLegible));
      setFirstCut(cut === 0);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  });
  return { fitting: Math.min(fitting, count), isFirstCut };
}

/** Milliseconds. Whoever types does not wait that long before a space. */
const pause = 1500;

/**
 * An offer can appear while the user goes through the fields with Tab. Whoever then types a name of two words does
 * not mean to take the offer with the space. `data-between-fields` keeps the letters from the keys of the page.
 */
function useNoTyping() {
  const typed = useRef(Number.NEGATIVE_INFINITY);
  return (event: KeyboardEvent) => {
    if (/^[\p{L}\p{N}]$/u.test(event.key)) typed.current = event.timeStamp;
    if (event.key !== ' ' || event.timeStamp - typed.current > pause) return;
    event.preventDefault();
    event.stopPropagation();
  };
}

/**
 * The button of a taken offer goes away. The keyboard goes on with the next offer, or in the field after the last
 * one. A pointer needs no focus in the field, and a finger would open a keyboard there.
 */
function useGoOn(area: RefObject<HTMLElement | null>) {
  interface Taken {
    line: HTMLElement;
    /** The place of the offer, for the keyboard. */
    index: number | undefined;
  }
  const taken = useRef<Taken>(undefined);
  const focusNext = ({ line, index }: Taken) => {
    // Without an offer, the area is gone too.
    const left = [...line.querySelectorAll<HTMLElement>('[data-between-fields] button:not([data-cut])')];
    const next = index === undefined ? line : (left[Math.min(index, left.length - 1)] ?? inputOf(line));
    next?.focus({ preventScroll: true });
  };
  useLayoutEffect(() => {
    if (!taken.current) return;
    focusNext(taken.current);
    taken.current = undefined;
  });
  const lineOf = () => area.current?.closest<HTMLElement>('[data-field]');
  return {
    fromLine: (index?: number) => {
      const line = lineOf();
      if (line) taken.current = { line, index };
    },
    /** The menu gives the focus back to its button, and only later. The button can be gone by then. */
    fromMenu: (index?: number) => {
      const line = lineOf();
      const opener = line?.querySelector('[data-between-fields] [aria-haspopup]') ?? null;
      if (line) findLostFocus(opener, () => focusNext({ line, index }));
    },
  };
}

/** What the server suggests for one field, beside its label. */
export function Offers({ label, offers }: { label: string; offers: Offer[] }) {
  const { text } = useLanguage();
  const line = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const { fitting, isFirstCut } = useFitting(line, offers.length);
  const onKeyDownCapture = useNoTyping();
  const goOn = useGoOn(area);
  if (!offers.length) return null;
  const press = (index: number, { pointerType }: PressEvent) => {
    // Another offer comes to the place of this one.
    ignoreSecondClick();
    goOn.fromLine(pointerType === 'keyboard' || pointerType === 'virtual' ? index : undefined);
    offers[index]?.take();
  };
  const choose = (index: number) => {
    const isKeyboard = !!document.activeElement?.matches('[role=menuitem][data-focus-visible]');
    goOn.fromMenu(isKeyboard ? index : undefined);
    offers[index]?.take();
  };
  return (
    <div
      ref={area}
      className={styles.beside}
      data-label={label}
      data-between-fields
      onKeyDownCapture={onKeyDownCapture}
    >
      <Toolbar aria-label={text('suggestions-for', { field: label })} className={styles.toolbar ?? ''}>
        <div ref={line} className={styles.offers}>
          {offers.map((offer, index) => (
            <Hint key={offer.key} text={offer.fullName ?? offer.name} isOff={index > 0 || !isFirstCut}>
              <Button
                {...(offer.isBefore && { 'aria-label': text('suggestion-back', { name: offer.name }) })}
                className={styles.offer ?? ''}
                data-cut={index >= fitting || undefined}
                onPress={(event) => press(index, event)}
              >
                {offer.isBefore ? <RestoreIcon /> : <PlusIcon />}
                <span dir="auto">{offer.name}</span>
              </Button>
            </Hint>
          ))}
        </div>
        {fitting < offers.length && (
          <MenuOf
            aria-label={text('suggestions-for', { field: label })}
            button={
              <Button className={`${styles.offer} ${styles.more}`}>
                {text('suggestions-more', { count: offers.length - fitting })}
              </Button>
            }
          >
            {offers.map((offer, index) => (
              <Action
                key={offer.key}
                id={offer.key}
                isName
                icon={offer.isBefore ? <RestoreIcon /> : <PlusIcon />}
                onAction={() => choose(index)}
              >
                {offer.fullName ?? offer.name}
              </Action>
            ))}
          </MenuOf>
        )}
      </Toolbar>
    </div>
  );
}

type NewNames = {
  kind: 'tags' | 'correspondents' | 'document_types';
  heading: string;
  names: string[];
};

/** A choice here lasts for the open document. It never writes a preference. */
export function ModelTools({
  suggestions,
  groups,
  create,
  count,
}: {
  suggestions: SuggestionsState;
  groups: NewNames[];
  create: (label: { kind: NewNames['kind']; name: string }) => void;
  count: number;
}) {
  const { text } = useLanguage();
  const { source, preferred, choose } = suggestions;
  const labels = {
    ml: text('suggestions-learned'),
    ai: text('suggestions-ai'),
    both: text('suggestions-both'),
  };
  const options = Object.keys(labels) as Source[];
  const changed = source !== preferred;
  const available = groups.filter((group) => group.names.length > 0);
  const number = available.reduce((total, group) => total + group.names.length, 0);
  const description = [text('suggestions-source'), labels[source]];
  if (changed) description.push(text('suggestions-changed'));
  return (
    <div className={styles.modelTools}>
      <div className={styles.sources}>
        <MenuOf
          aria-label={text('suggestions-source')}
          button={
            <ActionButton aria-label={description.join(' · ')}>
              <span className={styles.source}>{labels[source]}</span>
              {changed && <span aria-hidden="true" className={styles.changed} />}
              <DownIcon />
            </ActionButton>
          }
        >
          <MenuPart
            title={text('suggestions-source')}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={[source]}
            onSelectionChange={(keys) => {
              if (keys === 'all') return;
              const key = options.find((option) => keys.has(option));
              if (key) choose(key);
            }}
          >
            {options.map((option) => (
              <Action key={option} id={option}>
                {labels[option]}
              </Action>
            ))}
          </MenuPart>
        </MenuOf>
        {groups.length > 0 && (
          <MenuOf
            aria-label={text('suggestions-new')}
            button={
              <ActionButton isDisabled={!number}>
                <span className={styles.source}>{text('suggestions-new')}</span>
                <DownIcon />
              </ActionButton>
            }
          >
            {available.map(({ kind, heading, names }) => (
              <MenuPart key={kind} title={heading}>
                {names.map((name) => (
                  <Action
                    key={name}
                    id={JSON.stringify([kind, name])}
                    isName
                    onAction={() => create({ kind, name })}
                  >
                    {name}
                  </Action>
                ))}
              </MenuPart>
            ))}
          </MenuOf>
        )}
      </div>
      <AskSuggestions suggestions={suggestions} count={count + number} />
    </div>
  );
}

/** Asks for suggestions and says how many are left. */
export function AskSuggestions({
  label,
  suggestions: { answer, isAsking, hasFailed, ask },
  count,
}: {
  label?: string;
  suggestions: SuggestionsState;
  count: number;
}) {
  const { text } = useLanguage();
  const state = () => {
    if (isAsking) return '';
    if (hasFailed) return text('suggestions-failed');
    if (!answer) return '';
    const found = Object.values(answer).some((entries) => entries.length > 0);
    return count > 0 || !found ? text('suggestions-count', { count }) : text('suggestions-none-left');
  };
  const action = () => {
    if (isAsking) return text('suggestions-asking');
    if (hasFailed) return text('try-again');
    return text(answer ? 'suggestions-again' : 'suggestions-ask');
  };
  return (
    <div className={label ? styles.beside : styles.modelAsk} data-label={label}>
      <div className={styles.ask}>
        <span role="status" className={hasFailed ? styles.failed : undefined}>
          {state()}
        </span>
        <Button className={styles.asker ?? ''} {...(isAsking ? { 'aria-disabled': true } : { onPress: ask })}>
          {action()}
        </Button>
      </div>
    </div>
  );
}

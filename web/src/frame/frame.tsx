import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Dialog, Modal, ModalOverlay, RouterProvider } from 'react-aria-components';
import { type NavigateOptions, Outlet, useHref, useLocation, useNavigate, useNavigation } from 'react-router';
import { pageAddress } from '../address.ts';
import { useListAddress } from '../documents/display.ts';
import { askedToClose, askToClose, forgetOpen, hasOpen, subscribeToOpen } from '../documents/open/kept.ts';
import { useKeysEverywhere } from '../keys/use-keys.ts';
import { Popups } from '../notices/popups.tsx';
import { may } from '../pages/table.ts';
import { EndPlace } from '../parts/at-end.tsx';
import { IconButton } from '../parts/button.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { useNarrow } from '../parts/media.ts';
import { CrossIcon } from '../parts/start-icons.tsx';
import { forgetUnsaved, hasUnsaved, UnsavedQuestion } from '../parts/unsaved.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { type TabMessage, tabs } from '../start/load.ts';
import { StartFailed } from '../start/start-failed.tsx';
import { useLanguage } from '../text/language.tsx';
import { DropArea } from '../uploads/drop-area.tsx';
import { UploadPanel } from '../uploads/panel.tsx';
import { UploadControls } from '../uploads/upload-button.tsx';
import styles from './frame.module.css';
import { type Guide, InTour, ShowGuide } from './guide.ts';
import { ArrangeButton, Navigation, Sidebar } from './navigation.tsx';
import { AwayNotice, SignedOutDialog } from './server-notices.tsx';
import { TopBar } from './top-bar.tsx';

const loadCheck = async () => (await import('./version.tsx')).CheckVersion;

const loadOpen = async () => (await import('../documents/open/host.tsx')).OpenDocumentsHost;
const loadArrange = async () => (await import('./arrange-dialog.tsx')).ArrangeDialog;
const loadKeyboard = async () => (await import('../keys/keyboard-dialog.tsx')).KeyboardDialog;

declare module 'react-aria-components' {
  interface RouterConfig {
    /** `leaves` is for the page of the server that ends the session. */
    routerOptions: NavigateOptions & { leaves?: boolean };
  }
}

/** In a narrow window, the navigation covers the page until the user picks an entry. */
function Drawer({
  isOpen,
  onClose,
  onArrange,
}: {
  isOpen: boolean;
  onClose: () => void;
  onArrange: () => void;
}) {
  const { text } = useLanguage();
  return (
    <ModalOverlay
      className={styles.veil ?? ''}
      isOpen={isOpen}
      onOpenChange={(open) => !open && onClose()}
      isDismissable
    >
      <Modal className={styles.drawer ?? ''}>
        <Dialog className={styles.drawerContent ?? ''} aria-label={text('navigation')}>
          <IconButton label={text('close-navigation')} icon={<CrossIcon />} onPress={onClose} />
          <Navigation />
          <ArrangeButton onPress={onArrange} />
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

/** What stands around every page: the bar at the top, the navigation, and what the server has to say. */
export function Frame() {
  const { text } = useLanguage();
  const { failure, uploads } = useApp();
  const navigate = useNavigate();
  const hasDrawer = useNarrow('tablet');
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  // Each new file opens the panel again.
  const newestUpload = useSyncExternalStore(uploads.subscribe, () => uploads.current()[0]?.id);
  const hasUploads = newestUpload !== undefined;
  const [isPanelOpen, setIsPanelOpen] = useState(false);
  const [shownUpload, setShownUpload] = useState(0);
  if (hasUploads && newestUpload > shownUpload) {
    setShownUpload(newestUpload);
    setIsPanelOpen(true);
  }
  const foldPanel = () => {
    setIsPanelOpen(false);
    document.getElementById('uploads-button')?.focus();
  };
  const [isKeyboardOpen, setIsKeyboardOpen] = useState(false);
  const [isArranging, setIsArranging] = useState(false);
  const [guide, setGuide] = useState<Guide>();
  const showGuide = (next: Guide) => {
    setIsMenuOpen(false);
    setGuide(next);
  };
  const backToMenu = hasDrawer ? () => document.getElementById('menu-button')?.focus() : undefined;
  const myself = useMyself();
  const list = useListAddress();
  const focusSearch = useRef<() => void>(null);
  const byKey = (to: string) => () => navigate(to, { state: { byKey: true } });
  useKeysEverywhere(text('keys-everywhere'), [
    { key: 'h', meaning: text('title-dashboard'), run: byKey('/dashboard') },
    may(myself, 'view_document') && { key: 'd', meaning: text('title-documents'), run: byKey(list) },
    may(myself, 'change_uisettings') && {
      key: 's',
      meaning: text('title-settings'),
      run: byKey('/settings'),
    },
    { key: '/', meaning: text('global-search'), run: () => focusSearch.current?.() },
    { key: '?', meaning: text('key-list-meaning'), run: () => setIsKeyboardOpen(true) },
  ]);
  const isLoading = useNavigation().state !== 'idle';
  const closing = useSyncExternalStore(subscribeToOpen, askedToClose);
  const hasDocuments = useSyncExternalStore(subscribeToOpen, hasOpen);
  const needsHost = hasDocuments || !!closing;
  if (isMenuOpen && closing) setIsMenuOpen(false);
  /** What the user has open belongs to the user, and goes before the session does. */
  const signOut = () => {
    forgetUnsaved();
    forgetOpen();
    tabs.postMessage('signed-out' satisfies TabMessage);
    location.assign(pageAddress('accounts/logout/'));
  };
  const content = useRef<HTMLElement>(null);
  const [end, setEnd] = useState<HTMLElement | null>(null);
  const { pathname, search, key } = useLocation();
  // A bare #content would lead to <base href>, which is another page.
  const contentAddress = useHref({ pathname, search, hash: '#content' });
  // The last part of a document address is a section of the same page.
  const page = pathname.split('/').slice(0, 3).join('/');
  const shownPage = useRef(page);

  // A screen reader starts to read at the new page, as after a full page load.
  // A page can choose a better place itself, for example the row that the user came from.
  useEffect(() => {
    const area = content.current;
    const hasFocus = document.activeElement !== area && area?.contains(document.activeElement);
    if (!guide?.tour && shownPage.current !== page && !hasFocus) area?.focus();
    shownPage.current = page;
  }, [page, guide?.tour]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: each change of the address closes the menu
  useEffect(() => setIsMenuOpen(false), [key]);

  return (
    <RouterProvider
      navigate={(to, options) => {
        if (!options?.leaves) return navigate(to, options);
        return hasUnsaved() ? askToClose('sign-out') : signOut();
      }}
      useHref={useHref}
    >
      {hasDrawer && !isMenuOpen && typeof myself.settings.depaper_version === 'string' && (
        <LaterPart load={loadCheck} waiting={null} />
      )}
      <ShowGuide value={showGuide}>
        <div className={styles.frame}>
          <a className={styles.skip} href={contentAddress}>
            {text('skip-to-content')}
          </a>
          <TopBar
            focusSearch={focusSearch}
            onKeyboard={() => setIsKeyboardOpen(true)}
            onMenu={hasDrawer ? () => setIsMenuOpen(true) : undefined}
            actions={<UploadControls isOpen={isPanelOpen} onOpen={setIsPanelOpen} />}
          />
          <AwayNotice />
          {!hasDrawer && <Sidebar onArrange={() => setIsArranging(true)} />}
          <main id="content" ref={content} tabIndex={-1} className={styles.content}>
            <div className={styles.progress} hidden={!isLoading} />
            <EndPlace value={end}>
              <InTour value={!!guide?.tour}>{failure ? <StartFailed error={failure} /> : <Outlet />}</InTour>
            </EndPlace>
          </main>
          <div ref={setEnd} className={styles.end} />
        </div>
        {hasDrawer && (
          <Drawer
            isOpen={isMenuOpen}
            onClose={() => setIsMenuOpen(false)}
            onArrange={() => {
              setIsMenuOpen(false);
              setIsArranging(true);
            }}
          />
        )}
      </ShowGuide>
      <LaterDialog
        load={loadArrange}
        isOpen={isArranging}
        onClose={() => setIsArranging(false)}
        // The menu gives the focus to its button in the next frame. On a slow phone, the dialog is there before.
        onFocusLost={backToMenu}
      />
      {guide && (
        <LaterDialog load={guide.load} isOpen onClose={() => setGuide(undefined)} onFocusLost={backToMenu} />
      )}
      {/* A lost connection can interrupt the first upload. Its status must work offline. */}
      {hasUploads && isPanelOpen && <UploadPanel onClose={foldPanel} />}
      <LaterDialog load={loadKeyboard} isOpen={isKeyboardOpen} onClose={() => setIsKeyboardOpen(false)} />
      <DropArea disabled={!!guide?.tour} />
      <Popups />
      <UnsavedQuestion />
      {needsHost && <LaterPart load={loadOpen} waiting={null} onSignOut={signOut} />}
      <SignedOutDialog />
    </RouterProvider>
  );
}

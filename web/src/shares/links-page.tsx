import { useMutation } from '@tanstack/react-query';
import { type ReactNode, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import type { ChoiceColumn } from '../parts/choice-table.tsx';
import { copyText } from '../parts/copy.ts';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { CopyIcon, InfoIcon, RestoreIcon, TrashIcon } from '../parts/icons.tsx';
import { useNarrow } from '../parts/media.ts';
import { Message, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowLink } from '../parts/row-link.tsx';
import { Tabs } from '../parts/tabs.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { AddressField } from './link-actions.tsx';
import { LinkList } from './link-list.tsx';
import styles from './links-page.module.css';
import { bundleStates, whyFailed, whyStopped } from './reasons.ts';
import {
  type Bundle,
  bundlesPageQuery,
  deleteBundle,
  deleteLink,
  deletionUncertain,
  getBundle,
  linksPageQuery,
  packAgain,
  type ShareLink,
  shareAddress,
} from './requests.ts';

/** All links that the user can see: to one document in one tab, to a ZIP file in the other one. */
export function ShareLinksPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const [address] = useSearchParams();
  const [seesLinks, seesBundles] = [may(myself, 'view_sharelink'), may(myself, 'view_sharelinkbundle')];
  const areBundles = seesBundles && (!seesLinks || address.get('type') === 'bundles');
  const current = (isOpen: boolean) => (isOpen ? { 'aria-current': 'page' as const } : {});
  return (
    <Page title={text('title-share-links')}>
      <p>{text('shares-help')}</p>
      <Tabs label={text('title-share-links')}>
        {seesLinks && (
          <Link to="/share-links" {...current(!areBundles)}>
            {text('shares-documents')}
          </Link>
        )}
        {seesBundles && (
          <Link to="/share-links?type=bundles" {...current(areBundles)}>
            {text('shares-bundles')}
          </Link>
        )}
      </Tabs>
      {areBundles ? <Bundles /> : <Links />}
    </Page>
  );
}

function Links() {
  const { text } = useLanguage();
  const formats = useFormats();
  const isPhone = useNarrow('phone');
  const actions = useActions(deleteLink);
  const titleOf = ({ document_title: title, document }: ShareLink) =>
    title || text('untitled', { id: String(document) });
  /** A document can have several links, so the buttons need more than its title. */
  const nameOf = (link: ShareLink) => text('shares-link', { title: titleOf(link), id: String(link.id) });
  const end = ({ expiration, link_details: details }: ShareLink) => (
    <End expiration={expiration} isOver={details?.state === 'expired'} />
  );
  const version = ({ file_version: file }: ShareLink) =>
    text(file === 'original' ? 'share-of-original' : 'share-of-archive');
  const name = (link: ShareLink) => {
    const reason = whyStopped[link.link_details?.state ?? ''];
    return (
      <div className={styles.name}>
        <RowLink to={`/documents/${link.document}/details`} className={styles.title}>
          <bdi>{titleOf(link)}</bdi>
        </RowLink>
        <CopyId id={link.document} />
        {link.pinned_version !== undefined && (
          <span className={styles.more}>{text('share-of-version', { id: String(link.pinned_version) })}</span>
        )}
        <Creator details={link.link_details} />
        {isPhone && (
          <>
            <span className={styles.more}>{[version(link), formats.time(link.created)].join(' · ')}</span>
            <span className={styles.more}>{end(link)}</span>
          </>
        )}
        {reason && <span className={styles.alarm}>{text(reason)}</span>}
      </div>
    );
  };
  const columns: ChoiceColumn<ShareLink>[] = [
    {
      id: 'document__title',
      title: text('column-title'),
      width: `minmax(${isPhone ? 0 : '12rem'}, 1fr)`,
      cell: name,
      isName: true,
      isSortable: true,
    },
  ];
  if (!isPhone)
    columns.push(
      {
        id: 'created',
        title: text('shares-created'),
        width: 'max-content',
        cell: ({ created }) => formats.time(created),
        isSortable: true,
      },
      {
        id: 'expiration',
        title: text('shares-ends'),
        width: 'max-content',
        cell: end,
        isSortable: true,
      },
      { id: 'version', title: text('shares-version'), width: 'max-content', cell: version },
    );
  return (
    <LinkList<ShareLink>
      list="share_links"
      query={linksPageQuery}
      sortable={['document__title', 'created', 'expiration']}
      columns={columns}
      nameOf={titleOf}
      actions={(link) => (
        <Actions
          {...actions}
          link={link}
          name={nameOf(link)}
          canCopy={link.link_details?.state !== 'expired'}
          mayDelete={link.link_details?.can_be_deleted === true}
        />
      )}
      empty={{ title: text('share-links-none'), help: text('share-links-none-help') }}
    >
      <Dialogs {...actions} question={text('shares-ask-link', { name: actions.name })} />
    </LinkList>
  );
}

function Bundles() {
  const { text } = useLanguage();
  const formats = useFormats();
  const isPhone = useNarrow('phone');
  const mayPack = may(useMyself(), 'add_sharelinkbundle');
  const failureText = useFailureText();
  const actions = useActions(deleteBundle);
  const [explained, setExplained] = useState<Bundle>();
  const [isExplaining, setExplaining] = useState(false);
  const [review, setReview] = useState<Bundle>();
  const closeReview = () => setReview(undefined);
  const again = useMutation({
    mutationFn: async (before: Bundle) => {
      if (before.last_error?.exception_type === 'QuarantinedBundle') {
        const current = await getBundle(before.id);
        if (
          current.status !== 'failed' ||
          current.last_error?.exception_type !== 'QuarantinedBundle' ||
          current.slug !== before.slug
        ) {
          closeReview();
          notify({ kind: 'info', text: text('bundle-changed') });
          return;
        }
        if (
          current.documents.join() !== before.documents.join() ||
          current.file_version !== before.file_version
        ) {
          setReview(current);
          notify({ kind: 'info', text: text('bundle-changed') });
          return;
        }
        closeReview();
      }
      await packAgain(before.id);
    },
    onError: (error) => notify({ kind: 'alarm', text: failureText(error) }),
    onSettled: (_answer, _error, _bundle, _result, { client }) =>
      client.invalidateQueries({ queryKey: ['share-lists'] }),
  });
  const nameOf = ({ id, created }: Bundle) =>
    text('shares-bundle', { id: String(id), time: formats.time(created) });
  const end = ({ expiration, bundle_details: details }: Bundle) => (
    <End expiration={expiration} isOver={details?.state === 'expired'} />
  );
  const facts = ({ document_count: count, size_bytes: size, file_version: file }: Bundle) =>
    [
      count ? text('document-count', { count }) : text('shares-no-documents'),
      size === null ? '' : formats.fileSize(size),
      text(file === 'original' ? 'share-of-original' : 'share-of-archive'),
    ].filter(Boolean);
  const state = (bundle: Bundle) => {
    const { status, bundle_details: details } = bundle;
    const reason = whyStopped[details?.state ?? ''];
    return (
      <div className={styles.name}>
        <span className={status === 'failed' ? styles.alarm : undefined}>
          {text(bundleStates[status as keyof typeof bundleStates] ?? 'bundle-pending')}
        </span>
        {status === 'failed' && <span className={styles.more}>{text(whyFailed(bundle))}</span>}
        {reason && status === 'ready' && <span className={styles.alarm}>{text(reason)}</span>}
      </div>
    );
  };
  const name = (bundle: Bundle) => (
    <div className={styles.name}>
      <span>{formats.time(bundle.created)}</span>
      {/* The log of the server names a bundle only by it. */}
      <span className={styles.more}>{text('object-id', { id: String(bundle.id) })}</span>
      <Creator details={bundle.bundle_details} />
      {isPhone && state(bundle)}
      {isPhone && <span className={styles.more}>{facts(bundle).join(' · ')}</span>}
      {isPhone && <span className={styles.more}>{end(bundle)}</span>}
    </div>
  );
  const columns: ChoiceColumn<Bundle>[] = [
    {
      id: 'created',
      title: text('shares-created'),
      width: isPhone ? 'minmax(0, 1fr)' : 'max-content',
      cell: name,
      isName: true,
      isSortable: true,
    },
  ];
  if (!isPhone)
    columns.push(
      {
        id: 'status',
        title: text('shares-state'),
        width: 'minmax(10rem, 1fr)',
        cell: state,
        isSortable: true,
      },
      {
        id: 'built',
        title: text('shares-built'),
        width: 'max-content',
        cell: ({ built_at: time }) => (time ? formats.time(time) : '–'),
      },
      {
        id: 'content',
        title: text('shares-content'),
        width: 'max-content',
        cell: (bundle) => (
          <div className={styles.name}>
            {facts(bundle).map((fact) => (
              <span key={fact}>{fact}</span>
            ))}
          </div>
        ),
      },
      {
        id: 'expiration',
        title: text('shares-ends'),
        width: 'max-content',
        cell: end,
        isSortable: true,
      },
    );
  return (
    <LinkList<Bundle>
      list="share_link_bundles"
      query={bundlesPageQuery}
      sortable={['created', 'status', 'expiration']}
      columns={columns}
      nameOf={nameOf}
      actions={(bundle) => (
        <Actions
          {...actions}
          link={bundle}
          name={nameOf(bundle)}
          canCopy={bundle.status === 'ready' && bundle.bundle_details?.state !== 'expired'}
          mayDelete={bundle.bundle_details?.can_be_deleted === true}
        >
          {bundle.status === 'failed' && (
            <IconButton
              label={text('shares-explain', { name: nameOf(bundle) })}
              icon={<InfoIcon />}
              onPress={() => {
                setExplained(bundle);
                setExplaining(true);
              }}
            />
          )}
          {bundle.status === 'failed' && mayPack && (
            <IconButton
              label={text('shares-again', { name: nameOf(bundle) })}
              icon={<RestoreIcon />}
              isDisabled={again.isPending}
              onPress={() => {
                if (bundle.last_error?.exception_type === 'QuarantinedBundle') setReview(bundle);
                else again.mutate(bundle);
              }}
            />
          )}
        </Actions>
      )}
      empty={{ title: text('bundles-none'), help: text('bundles-none-help') }}
    >
      <Dialogs {...actions} question={text('shares-ask-bundle', { name: actions.name })} />
      <Dialog
        title={text('bundle-restore')}
        isOpen={!!review}
        onClose={() => {
          if (!again.isPending) closeReview();
        }}
        actions={
          <>
            <ActionButton isDisabled={again.isPending} onPress={closeReview}>
              {text('cancel')}
            </ActionButton>
            <ActionButton
              main
              isDisabled={!review?.documents.length || !mayPack || again.isPending}
              onPress={() => {
                if (review) again.mutate(review);
              }}
            >
              {text('bundle-publish')}
            </ActionButton>
          </>
        }
      >
        <p>{text('bundle-public')}</p>
        <p>
          {review?.documents.length
            ? text('bundle-current', { ids: review.documents.join(', ') })
            : text('bundle-no-documents')}
        </p>
      </Dialog>
      <Dialog
        title={text('bundle-why')}
        isOpen={isExplaining}
        onClose={() => setExplaining(false)}
        actions={<ActionButton onPress={() => setExplaining(false)}>{text('close')}</ActionButton>}
      >
        {explained && <Explanation bundle={explained} />}
      </Dialog>
    </LinkList>
  );
}

function Explanation({ bundle }: { bundle: Bundle }) {
  const { text } = useLanguage();
  const formats = useFormats();
  const { exception_type: kind, message, timestamp } = bundle.last_error ?? {};
  return (
    <>
      <p>{text(whyFailed(bundle))}</p>
      <dl className={styles.facts}>
        {timestamp && (
          <>
            <dt>{text('bundle-why-time')}</dt>
            <dd>{formats.time(timestamp)}</dd>
          </>
        )}
        {(kind || message) && (
          <>
            <dt>{text('bundle-why-words')}</dt>
            {/* The server writes it in English for its administrator. */}
            <dd lang="en" dir="ltr" translate="no">
              {[kind, message].filter(Boolean).join(': ')}
            </dd>
          </>
        )}
      </dl>
    </>
  );
}

function End({ expiration, isOver }: { expiration: string | null; isOver: boolean }) {
  const { text } = useLanguage();
  const formats = useFormats();
  if (expiration === null) return text('share-endless');
  const time = formats.time(expiration);
  return isOver ? (
    <span className={styles.over}>{text('shares-over', { time })}</span>
  ) : (
    text('share-until', { time })
  );
}

/** Only an administrator sees the links of other users here. */
function Creator({ details }: { details: ShareLink['link_details'] }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { creator } = details ?? {};
  if (!creator || creator.id === myself.user.id) return null;
  return <span className={styles.more}>{text('share-by', { name: creator.username })}</span>;
}

interface Named {
  id: number;
  slug: string;
}

/** What the questions of a list are about, and the way to the server. A question keeps it while it goes away. */
function useActions(deleteOne: (id: number) => Promise<void>) {
  const { text } = useLanguage();
  const { language } = useApp();
  const myself = useMyself();
  const [about, setAbout] = useState<{ link: Named; name: string }>();
  const [open, setOpen] = useState<'question' | 'address'>();
  const begin = (what: 'question' | 'address', link: Named, name: string) => {
    setAbout({ link, name });
    setOpen(what);
  };
  const deletion = useMutation({
    mutationFn: ({ id }: Named) => deleteOne(id),
    onSuccess: () => {
      setOpen(undefined);
      notify({ kind: 'good', text: language.current().text('share-deleted') });
    },
    onSettled: (_answer, _error, _link, _result, { client }) =>
      client.invalidateQueries({ queryKey: ['share-lists'] }),
  });
  return {
    link: about?.link,
    name: about?.name ?? '',
    open,
    deletion,
    close: () => setOpen(undefined),
    ask: (link: Named, name: string) => {
      deletion.reset();
      begin('question', link, name);
    },
    copy: async (link: Named, name: string) => {
      try {
        await copyText(shareAddress(link.slug, myself));
        notify({ kind: 'good', text: text('share-copied') });
      } catch {
        begin('address', link, name);
      }
    },
  };
}

type ListActions = ReturnType<typeof useActions>;

function Actions({
  link,
  name,
  canCopy,
  mayDelete,
  copy,
  ask,
  children,
}: Pick<ListActions, 'copy' | 'ask'> & {
  link: Named;
  name: string;
  canCopy: boolean;
  mayDelete: boolean;
  children?: ReactNode;
}) {
  const { text } = useLanguage();
  return (
    <>
      {canCopy && (
        <IconButton
          label={text('share-copy', { link: name })}
          icon={<CopyIcon />}
          onPress={() => void copy(link, name)}
        />
      )}
      {children}
      {mayDelete && (
        <IconButton
          label={text('share-delete', { link: name })}
          icon={<TrashIcon />}
          onPress={() => ask(link, name)}
        />
      )}
    </>
  );
}

function Dialogs({ link, open, close, deletion, question }: ListActions & { question: string }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { error } = deletion;
  return (
    <>
      <RemovalQuestion
        title={text('shares-ask')}
        confirm={text('share-delete-now')}
        isOpen={open === 'question'}
        isBusy={deletion.isPending}
        error={deletionUncertain(error) ? null : error}
        onClose={close}
        onConfirm={() => link && deletion.mutate(link)}
      >
        <p>{question}</p>
        <p>{text('share-delete-ask')}</p>
        {error && deletionUncertain(error) && <Message kind="alarm">{text('share-delete-open')}</Message>}
      </RemovalQuestion>
      <Dialog
        title={text('share-address')}
        isOpen={open === 'address'}
        onClose={close}
        actions={<ActionButton onPress={close}>{text('close')}</ActionButton>}
      >
        {link && <AddressField address={shareAddress(link.slug, myself)} />}
      </Dialog>
    </>
  );
}

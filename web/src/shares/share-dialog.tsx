import { useMutation, useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import type { Document } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { copyLater } from '../parts/copy.ts';
import { Dialog } from '../parts/dialog.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { type FileOf, numberOf, type ShownFile } from '../viewer/file.ts';
import { AddressField, LinkLine } from './link-actions.tsx';
import { NewLinkFields } from './new-link-fields.tsx';
import { whyStopped } from './reasons.ts';
import {
  createLink,
  daysLeft,
  daysOf,
  deleteLink,
  isForbidden,
  linksQuery,
  type Period,
  type ShareLink,
  shareAddress,
} from './requests.ts';
import styles from './shares.module.css';

export interface ShareDialogProps {
  document: FileOf & Pick<Document, 'user_can_change'>;
  file: ShownFile;
  title: string;
  isOpen: boolean;
  onClose: () => void;
}

/** The links to one document, and a new one. */
export function ShareDialog(props: ShareDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ document, file, title, onClose }: ShareDialogProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const seesAll = document.user_can_change === true;
  const { data: cached, error, refetch } = useQuery(linksQuery(document, seesAll));
  const links = isForbidden(error) ? undefined : cached;
  const stays = useFocusStays('button');
  const canCreate = may(myself, 'add_sharelink') && !isForbidden(error);
  const { hasArchive } = file;
  const [period, setPeriod] = useState<Period>('7');
  const [isArchive, setArchive] = useState(true);
  const creation = useMutation({
    mutationFn: async () => {
      const link = createLink(numberOf(file), isArchive && hasArchive, daysOf(period));
      const address = link.then(({ slug }) => shareAddress(slug, myself));
      const copied = copyLater(address).then(
        () => true,
        () => false,
      );
      return { address: await address, isCopied: await copied };
    },
    // The server can have the link, also without an answer.
    onSettled: () => refetch(),
  });
  const { data: created } = creation;
  const create = () => {
    ignoreSecondClick();
    creation.mutate();
  };
  return (
    <Dialog
      isForm
      title={text('share-title')}
      isOpen
      onClose={onClose}
      actions={
        <>
          {canCreate && (
            <ActionButton main isDisabled={creation.isPending} onPress={create}>
              {text('share-create')}
            </ActionButton>
          )}
          <ActionButton onPress={onClose}>{text('close')}</ActionButton>
        </>
      }
    >
      <p>{text('share-help')}</p>
      <section {...stays} className={styles.part} aria-label={text('share-links')}>
        <h3>{text('share-links')}</h3>
        {error && <Failure error={error} onRetry={() => void refetch()} />}
        {!links && !error && <Loading />}
        {links?.length === 0 && <p className={styles.soft}>{text('share-none')}</p>}
        {links && links.length > 0 && (
          <ul className={styles.links}>
            {links.map((link) => (
              <OneLink key={link.id} link={link} title={title} document={document.id} onDeleted={refetch} />
            ))}
          </ul>
        )}
      </section>
      {canCreate && (
        <section className={styles.part} aria-label={text('share-new')}>
          <h3>{text('share-new')}</h3>
          <p>{text('share-pinned', { id: String(numberOf(file)) })}</p>
          <NewLinkFields
            period={period}
            onPeriod={setPeriod}
            isArchive={isArchive}
            onArchive={setArchive}
            hasArchive={hasArchive}
          />
          {created?.isCopied && <Message kind="good">{text('share-created-copied')}</Message>}
          {created && !created.isCopied && <AddressField key={created.address} address={created.address} />}
          {creation.error &&
            (isAway(creation.error) ? (
              <Message kind="alarm">{text('share-create-open')}</Message>
            ) : (
              <Failure error={creation.error} />
            ))}
        </section>
      )}
    </Dialog>
  );
}

/** A link can end while the dialog is open. */
function useNow(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 20_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

function OneLink({
  link,
  title,
  document,
  onDeleted,
}: {
  link: ShareLink;
  title: string;
  document: number;
  onDeleted: () => Promise<unknown>;
}) {
  const { text } = useLanguage();
  const formats = useFormats();
  const myself = useMyself();
  const now = useNow();
  const { expiration, link_details: details } = link;
  const left = expiration === null ? undefined : daysLeft(expiration, now);
  const end =
    left === undefined
      ? text('share-endless')
      : left
        ? text('share-ends', { count: left })
        : text('share-ended');
  const creator = details?.creator;
  const isOwn = creator?.id === myself.user.id;
  // The reason is only for people who can do something about it.
  const { [details?.state ?? '']: known } = whyStopped;
  const reason = known && (isOwn || details?.can_be_deleted ? known : 'share-stopped');
  const facts = [
    text(link.file_version === 'original' ? 'share-of-original' : 'share-of-archive'),
    expiration !== null && text('share-until', { time: formats.time(expiration) }),
    (link.pinned_version !== undefined || link.document !== document) &&
      text('share-of-version', { id: String(link.pinned_version ?? link.document) }),
    text('share-made', { time: formats.time(link.created) }),
    creator && !isOwn && text('share-by', { name: creator.username }),
  ];
  const deleteNow = async () => {
    try {
      await deleteLink(link.id);
    } finally {
      await onDeleted();
    }
  };
  return (
    <LinkLine
      slug={link.slug}
      name={text('shares-link', { title: end, id: String(link.id) })}
      title={title}
      canCopy={left !== 0}
      onDelete={details?.can_be_deleted ? deleteNow : undefined}
    >
      <span className={left === 0 ? styles.ended : ''}>{end}</span>
      <span className={styles.soft}>{facts.filter(Boolean).join(' · ')}</span>
      {reason && left !== 0 && <span className={styles.stopped}>{text(reason)}</span>}
    </LinkLine>
  );
}

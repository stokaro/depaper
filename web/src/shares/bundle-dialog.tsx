import { useMutation, useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { Link } from 'react-router';
import { isAway } from '../api/failure.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { copyLater } from '../parts/copy.ts';
import { Dialog } from '../parts/dialog.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { AddressField, LinkLine } from './link-actions.tsx';
import { NewLinkFields } from './new-link-fields.tsx';
import { bundleStates, whyFailed } from './reasons.ts';
import {
  type Bundle,
  bundleQuery,
  createBundle,
  daysOf,
  deleteBundle,
  isInWork,
  type Period,
  packAgain,
  shareAddress,
} from './requests.ts';
import styles from './shares.module.css';

/** How many titles the dialog shows. */
const mostTitles = 10;

export interface BundleDialogProps {
  count: number;
  /** The documents that the dialog is about. Nothing, until the page knows them. */
  ids: readonly number[] | undefined;
  titles: ReadonlyMap<number, string>;
  isOpen: boolean;
  onClose: () => void;
  onFocusLost: () => void;
}

/** One link to all selected documents. The server packs them into a ZIP file, and the dialog follows that. */
export function BundleDialog({ count, ids, titles, isOpen, onClose, onFocusLost }: BundleDialogProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const [period, setPeriod] = useState<Period>('7');
  const [isArchive, setArchive] = useState(true);
  const creation = useMutation({
    mutationFn: async (files: readonly number[]) => {
      const bundle = createBundle(files, isArchive, daysOf(period));
      const address = bundle.then(({ slug }) => shareAddress(slug, myself));
      const copied = copyLater(address).then(
        () => true,
        () => false,
      );
      return { bundle: await bundle, address: await address, isCopied: await copied };
    },
  });
  const { data: created, error } = creation;
  const create = () => {
    ignoreSecondClick();
    if (ids) creation.mutate(ids);
  };
  return (
    <Dialog
      isForm
      title={text('bundle-title', { count })}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          {!created && (
            <ActionButton main isDisabled={!ids?.length || creation.isPending} onPress={create}>
              {text('share-create')}
            </ActionButton>
          )}
          <ActionButton onPress={onClose}>{text(created ? 'close' : 'cancel')}</ActionButton>
        </>
      }
    >
      <p>{text('bundle-help')}</p>
      {created ? (
        <Created {...created} onClose={onClose} />
      ) : (
        <>
          <Titles count={count} ids={ids} titles={titles} />
          <NewLinkFields
            period={period}
            onPeriod={setPeriod}
            isArchive={isArchive}
            onArchive={setArchive}
            hasArchive={undefined}
          />
          {error &&
            (isAway(error) ? (
              <Message kind="alarm">{text('share-create-open')}</Message>
            ) : (
              <Failure error={error} />
            ))}
        </>
      )}
    </Dialog>
  );
}

function Titles({ count, ids, titles }: Pick<BundleDialogProps, 'count' | 'ids' | 'titles'>) {
  const { text } = useLanguage();
  const shown = ids?.slice(0, mostTitles) ?? [];
  if (!shown.length) return null;
  return (
    <section className={styles.part} aria-label={text('bundle-documents')}>
      <h3>{text('bundle-documents')}</h3>
      <ul className={styles.titles}>
        {shown.map((id) => (
          <li key={id}>
            <bdi>{titles.get(id) || text('untitled', { id: String(id) })}</bdi>
          </li>
        ))}
      </ul>
      {count > shown.length && (
        <p className={styles.soft}>{text('bundle-more', { count: count - shown.length })}</p>
      )}
    </section>
  );
}

/** The link is there at once, and works when the server has packed the files. */
function Created({
  bundle,
  address,
  isCopied,
  onClose,
}: {
  bundle: Bundle;
  address: string;
  isCopied: boolean;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const formats = useFormats();
  const myself = useMyself();
  const seesBundles = may(myself, 'view_sharelinkbundle');
  const { data = bundle, error, refetch } = useQuery(bundleQuery(seesBundles ? bundle : undefined));
  const again = useMutation({ mutationFn: () => packAgain(bundle.id), onSettled: () => refetch() });
  const { status, size_bytes: size } = data;
  const state = text(bundleStates[status as keyof typeof bundleStates] ?? 'bundle-pending');
  return (
    <section className={styles.part} aria-label={text('bundle-link')}>
      <h3>{text('bundle-link')}</h3>
      {isCopied ? (
        <Message kind="good">{text('bundle-created-copied')}</Message>
      ) : (
        <AddressField address={address} />
      )}
      <ul className={styles.links}>
        <LinkLine
          slug={bundle.slug}
          name={text('bundle-link')}
          title={text('bundle-title', { count: data.document_count })}
          canCopy
          onDelete={
            may(myself, 'delete_sharelinkbundle')
              ? async () => {
                  await deleteBundle(bundle.id);
                  onClose();
                }
              : undefined
          }
        >
          {/* A screen reader hears each new state. */}
          {seesBundles && (
            <span role="status">
              {state}
              {size != null && ` · ${formats.fileSize(size)}`}
            </span>
          )}
          <span className={styles.soft}>
            {bundle.expiration
              ? text('share-ends-at', { time: formats.time(bundle.expiration) })
              : text('share-endless')}
          </span>
        </LinkLine>
      </ul>
      {isInWork(data) && <p className={styles.soft}>{text('bundle-wait')}</p>}
      {seesBundles && (
        <Link to="/share-links?type=bundles" onClick={onClose}>
          {text('title-share-links')}
        </Link>
      )}
      {status === 'failed' && (
        <Message
          kind="alarm"
          actions={
            <ActionButton isDisabled={again.isPending} onPress={() => again.mutate()}>
              {text('bundle-again')}
            </ActionButton>
          }
        >
          {text(whyFailed(data))}
        </Message>
      )}
      {error && <Failure error={error} onRetry={() => void refetch()} />}
      {again.error && <Failure error={again.error} />}
    </section>
  );
}

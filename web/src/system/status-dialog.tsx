import { skipToken, useIsMutating, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useEffect, useId } from 'react';
import { RequestError } from '../api/client.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { copyText } from '../parts/copy.ts';
import { Dialog } from '../parts/dialog.tsx';
import { AlarmIcon, CheckIcon, InfoIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { When } from '../parts/when.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { groupsOf, type Job, type Part, reportOf, type State, type SystemStatus } from './parts.ts';
import { deniedStatus, runningQuery, startJob, systemStatusQuery } from './queries.ts';
import styles from './status.module.css';
import { useIsLive } from './use-live.ts';

const states = {
  OK: { name: 'state-good', icon: <CheckIcon />, style: styles.good },
  WARNING: { name: 'state-warning', icon: <AlarmIcon />, style: styles.warning },
  ERROR: { name: 'state-problem', icon: <AlarmIcon />, style: styles.problem },
  DISABLED: { name: 'state-off', icon: <InfoIcon />, style: undefined },
} as const satisfies Record<State, unknown>;

const installations = {
  'bare-metal': 'install-system',
  docker: 'install-docker',
  kubernetes: 'install-kubernetes',
} as const;

const databases = { postgresql: 'PostgreSQL', mysql: 'MariaDB', sqlite: 'SQLite' } as const;
const isDatabase = (type: string): type is keyof typeof databases => Object.hasOwn(databases, type);

/** Whether everything works, for an administrator. It asks again as long as it is open. */
export function StatusDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const { data: last, error, refetch } = useQuery({ ...systemStatusQuery(isOpen), enabled: isOpen });
  const denied = deniedStatus(error);
  useEffect(() => {
    if (isOpen && denied) onClose();
  }, [denied, isOpen, onClose]);
  const data = denied ? undefined : last;
  const isLive = useIsLive();
  const copy = async () => {
    if (!data) return;
    try {
      await copyText(reportOf(data, isLive));
      notify({ kind: 'good', text: text('server-report-copied') });
    } catch {
      notify({ kind: 'alarm', text: text('server-report-not-copied') });
    }
  };
  return (
    <Dialog
      title={text('server-state')}
      isWide
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <>
          <ActionButton main onPress={onClose}>
            {text('close')}
          </ActionButton>
          {data && <ActionButton onPress={copy}>{text('server-report-copy')}</ActionButton>}
        </>
      }
    >
      {error && (
        <Failure error={error} onRetry={() => void refetch()}>
          {data && <p>{text('server-state-old')}</p>}
        </Failure>
      )}
      {data ? <Groups status={data} isLive={isLive} /> : !error && <Loading />}
    </Dialog>
  );
}

function Groups({ status, isLive }: { status: SystemStatus; isLive: boolean }) {
  const { text } = useLanguage();
  const { number } = useFormats();
  const { myself } = useApp();
  const groups = groupsOf(status, isLive);
  const { database, tasks, depaper } = status;
  const { summary } = tasks;
  const pending = database.migration_status.unapplied_migrations;
  // The page has asked for it at its start, so it is the version of the page.
  const own = myself.settings.depaper_version;
  const isOld = typeof own === 'string' && own !== status.depaper_version;
  // What can be wrong comes first, and what never changes is the end.
  return (
    <div className={styles.groups}>
      {isOld && (
        <Message
          kind="info"
          actions={<ActionButton onPress={() => location.reload()}>{text('page-load-again')}</ActionButton>}
        >
          {text('server-newer', { server: status.depaper_version, page: own })}
        </Message>
      )}
      <Group title={text('server-health')} parts={groups.health} />
      <Group title={text('server-folders')} parts={groups.folders} />
      <Group title={text('server-tasks')} parts={groups.tasks}>
        <Facts
          facts={[
            [text('fact-broker'), text('broker-not-needed')],
            [text('fact-imports'), number(depaper.imports.waiting)],
            ...(depaper.imports.waiting_since
              ? [[text('fact-oldest'), <When key="oldest" time={depaper.imports.waiting_since} />] as const]
              : []),
            [text('fact-tasks', { days: summary.days }), number(summary.total_count)],
            [text('fact-succeeded'), number(summary.success_count)],
            [text('fact-failed'), number(summary.failure_count)],
            [text('fact-waiting'), number(summary.pending_count)],
          ]}
        />
      </Group>
      <Group title={text('server-database')} parts={groups.database}>
        <Facts
          facts={[
            [text('fact-type'), isDatabase(database.type) ? databases[database.type] : database.type],
            [text('fact-name'), database.url],
            [text('fact-migration'), database.migration_status.latest_migration],
          ]}
        />
        {pending.length > 0 && (
          <details>
            <summary>{text('pending-migrations')}</summary>
            <ul>
              {pending.map((migration) => (
                <li key={migration}>
                  <bdi>{migration}</bdi>
                </li>
              ))}
            </ul>
          </details>
        )}
      </Group>
      <Group title={text('server-installation')}>
        <Facts
          facts={[
            [text('fact-version'), status.depaper_version],
            [text('fact-contract'), status.pngx_version],
            [text('fact-installation'), text(installations[status.install_type])],
            [text('fact-system'), status.server_os],
          ]}
        />
      </Group>
    </div>
  );
}

function Group({ title, parts = [], children }: { title: string; parts?: Part[]; children?: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id}>
      <h3 id={id}>{title}</h3>
      {parts.length > 0 && (
        <ul className={styles.parts}>
          {parts.map((part) => (
            <Line key={`${part.name} ${part.reason}`} part={part} />
          ))}
        </ul>
      )}
      {children}
    </section>
  );
}

function Facts({ facts }: { facts: (readonly [name: string, value: ReactNode])[] }) {
  return (
    <dl className={styles.facts}>
      {facts.map(([name, value]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>
            <bdi>{value}</bdi>
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Line({ part: { name, state, reason, time, job, space } }: { part: Part }) {
  const { text } = useLanguage();
  const { fileSize } = useFormats();
  const { user } = useMyself();
  const { name: word, icon, style } = states[state];
  const used = space && space.total > 0 ? 1 - space.free / space.total : undefined;
  return (
    <li>
      <span className={`${styles.icon} ${style ?? ''}`}>{icon}</span>
      <span className={styles.name}>{text(name)}</span>
      <span>{text(word)}</span>
      {time && <When time={time} />}
      {job && user.is_superuser && <StartButton job={job} name={text(name)} />}
      {space && (
        <span className={styles.space}>
          {text('space-free', { free: fileSize(space.free), total: fileSize(space.total) })}
        </span>
      )}
      {used !== undefined && (
        <span className={styles.track} aria-hidden="true">
          <span style={{ inlineSize: `${used * 100}%` }} />
        </span>
      )}
      {reason && <p dir="auto">{reason}</p>}
    </li>
  );
}

/** Starts a regular job at once, and says that it runs until it has ended. */
function StartButton({ job, name }: { job: Job; name: string }) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  // Both entry points can reopen the dialog while the request or the job is in progress.
  const mutationKey = ['start-job', job];
  const isAsked = useIsMutating({ mutationKey }) > 0;
  const { data: task } = useQuery<string | null>({
    queryKey: ['started-job', job],
    queryFn: skipToken,
    gcTime: Infinity,
  });
  const { data: isRunning = true, error, refetch } = useQuery(runningQuery(task ?? undefined));
  const isBusy = isAsked || (!!task && isRunning);
  useEffect(() => {
    if (!task || isRunning) return;
    queries.setQueryData(['started-job', job], null);
    void queries.invalidateQueries({ queryKey: ['system-status'], exact: true });
  }, [task, job, isRunning, queries]);
  const { mutate: start } = useMutation({
    mutationKey,
    mutationFn: () => startJob(job),
    onSuccess: (id) => {
      queries.setQueryData(['started-job', job], id);
    },
    onError: (failure) => {
      const unsure = !(failure instanceof RequestError) || failure.kind === 'away';
      const message = unsure ? text('job-unconfirmed', { name }) : text('job-not-started', { name });
      notify({ kind: 'alarm', text: message });
    },
  });
  if (task && error) {
    return (
      <>
        <span role="alert">{text('job-unknown')}</span>
        <ActionButton aria-label={text('job-retry', { name })} onPress={() => void refetch()}>
          {text('try-again')}
        </ActionButton>
      </>
    );
  }
  return (
    <>
      <ActionButton
        isDisabled={isBusy}
        aria-label={text(isBusy ? 'job-runs-of' : 'job-start', { name })}
        onPress={() => start()}
      >
        {text(isBusy ? 'job-runs' : 'job-start-now')}
      </ActionButton>
      <span role="status" className={styles.unseen}>
        {isBusy && text('job-runs')}
      </span>
    </>
  );
}

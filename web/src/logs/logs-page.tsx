import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { CheckField } from '../parts/check-field.tsx';
import { Loading } from '../parts/loading.tsx';
import { EmptyState, Failure } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { Tabs } from '../parts/tabs.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { fileOf, limitFrom, limits, logFrom, withLimit, withLog } from './address.ts';
import { LogView } from './log-view.tsx';
import styles from './logs-page.module.css';
import { logNamesQuery } from './requests.ts';

/** Milliseconds between two questions. */
const pause = 5000;

export function LogsPage() {
  const { text } = useLanguage();
  const { number } = useFormats();
  const [address, setAddress] = useSearchParams();
  const [isLive, setLive] = useState(true);
  // A log gets its file with its first line, so a new one can come at any time.
  const names = useQuery({ ...logNamesQuery, refetchInterval: isLive && pause });
  const limit = limitFrom(address);
  const name = logFrom(address) ?? names.data?.[0];
  const hasFile = name !== undefined && names.data?.includes(name);
  return (
    <Page isFilled title={text('title-logs')}>
      <div className={styles.body}>
        {names.isError && <Failure error={names.error} onRetry={() => void names.refetch()} />}
        {names.isPending && <Loading />}
        {names.data && names.data.length > 0 && (
          <Tabs label={text('title-logs')}>
            {names.data.map((one) => (
              <Link
                key={one}
                to={`/logs?${withLog(address, one)}`}
                {...(one === name && { 'aria-current': 'page' })}
              >
                <bdi dir="ltr" translate="no">
                  {fileOf(one)}
                </bdi>
              </Link>
            ))}
          </Tabs>
        )}
        <div className={styles.tools}>
          <div className={styles.limit}>
            <SelectField
              label={text('logs-limit')}
              value={limit}
              onChange={(next) => setAddress((before) => withLimit(before, next), { replace: true })}
              groups={[{ title: '', options: limits.map((id) => ({ id, label: number(Number(id)) })) }]}
            />
          </div>
          <CheckField label={text('logs-live')} value={isLive} onChange={setLive} />
        </div>
        {names.data && !hasFile && (
          <EmptyState title={text('logs-none')}>
            <p>{text('logs-none-help')}</p>
          </EmptyState>
        )}
        {hasFile && (
          <LogView key={`${name} ${limit}`} name={name} limit={Number(limit)} pause={isLive && pause} />
        )}
      </div>
    </Page>
  );
}

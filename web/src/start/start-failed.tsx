import type { RequestError } from '../api/client.ts';
import { Failure } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';

/** Stands in the frame when the server did not say who the user is. */
export function StartFailed({ error }: { error: RequestError }) {
  const { text } = useLanguage();
  return (
    <Page title={text('title-start-failed')}>
      <Failure error={error} onRetry={() => location.reload()} />
      <p>{text('start-failed')}</p>
    </Page>
  );
}

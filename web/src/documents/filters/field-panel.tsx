import { useQuery } from '@tanstack/react-query';
import { customFieldsQuery } from '../../api/queries.ts';
import styles from '../../custom-fields/query-editor.module.css';
import { QueryEditor } from '../../custom-fields/query-editor.tsx';
import { Failure } from '../../parts/message.tsx';
import { useLanguage } from '../../text/language.tsx';

export function FieldPanel({
  query,
  onChange,
  error,
}: {
  query: string;
  onChange: (next: string, typing?: boolean) => void;
  error: unknown;
}) {
  const { text } = useLanguage();
  const fields = useQuery(customFieldsQuery);
  return (
    <div className={styles.window}>
      {fields.isError && <Failure error={fields.error} onRetry={() => void fields.refetch()} />}
      {fields.isLoading && <p role="status">{text('loading')}</p>}
      {fields.data && <QueryEditor fields={fields.data} query={query} onChange={onChange} focus />}
      {!!error && <Failure error={error} />}
    </div>
  );
}

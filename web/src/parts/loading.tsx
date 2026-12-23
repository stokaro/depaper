import { useLanguage } from '../text/language.tsx';
import styles from './loading.module.css';

export function Loading() {
  const { text } = useLanguage();
  return (
    <p className={styles.loading} role="status">
      {text('loading')}
    </p>
  );
}

import { useState } from 'react';
import { FieldError, Form, Label, Text, TextField } from 'react-aria-components';
import { ActionButton } from '../parts/button.tsx';
// Only the look. The fields themselves bring a calendar and lists, and this form belongs to a small window.
import fields from '../parts/fields.module.css';
import { SecretInput } from '../parts/secret-input.tsx';
import { useLanguage } from '../text/language.tsx';
import { Locked } from './file-message.tsx';
import styles from './viewer.module.css';

/** Asks for the password of a file. After a wrong one it gets another `question`. */
export function PasswordForm({
  question,
  onAnswer,
}: {
  question: { isWrong: boolean };
  onAnswer: (password: string) => void;
}) {
  const { text } = useLanguage();
  const [password, setPassword] = useState('');
  // The message has done its work as soon as somebody types again.
  const [seen, setSeen] = useState<object>();
  const error = question.isWrong && seen !== question ? text('file-password-wrong') : undefined;
  return (
    <Form
      className={styles.question}
      onSubmit={(event) => {
        event.preventDefault();
        if (password) onAnswer(password);
        setPassword('');
      }}
    >
      <Locked />
      <TextField
        className={fields.field}
        type="password"
        value={password}
        onChange={(typed) => {
          setPassword(typed);
          if (typed) setSeen(question);
        }}
        isInvalid={!!error}
      >
        <Label className={fields.label}>{text('file-password')}</Label>
        <SecretInput autoComplete="off" />
        <Text slot="description" className={fields.hint}>
          {text('file-password-note')}
        </Text>
        <FieldError className={fields.error}>{error}</FieldError>
      </TextField>
      <p className={styles.unseen} role="status">
        {error}
      </p>
      <ActionButton main type="submit">
        {text('file-open')}
      </ActionButton>
    </Form>
  );
}

import { useQuery } from '@tanstack/react-query';
import { type KeyboardEvent, useState } from 'react';
import { templateHelp } from '../address.ts';
import { may } from '../pages/table.ts';
import { type Choice, ChoiceField, type Typed } from '../parts/choice-fields.tsx';
import { GrowingTextField } from '../parts/fields.tsx';
import { useFailureText } from '../parts/message.tsx';
import { useCalm, useTitleSearch } from '../parts/title-search.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { templateQuery } from './kinds.ts';
import styles from './label-dialog.module.css';

const example = '{{ created_year }}/{{ correspondent }}/{{ title }}';

/** The template of a storage path. The user can try it with a document before anything is saved. */
export function TemplateFields({
  value,
  onChange,
  error,
  hasDocuments,
}: {
  value: string;
  onChange: (value: string) => void;
  error: string | undefined;
  /** The storage path exists already, so files can move after a change. */
  hasDocuments: boolean;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  return (
    <>
      <div className={styles.template}>
        <GrowingTextField
          isCode
          label={text('template')}
          value={value}
          onChange={onChange}
          error={error}
          hint={text(hasDocuments ? 'template-moves' : 'template-hint', { example })}
        />
        <a href={templateHelp} target="_blank" rel="noreferrer">
          {text('template-help')}
        </a>
      </div>
      {may(myself, 'view_document') && <Preview template={value} />}
    </>
  );
}

function Preview({ template }: { template: string }) {
  const { text } = useLanguage();
  const [chosen, setChosen] = useState<Choice>();
  const [typed, setTyped] = useState<Typed>();
  const { items, found, ...search } = useTitleSearch(typed);
  // The list of React Aria has to know the chosen document, also while there is no text to search for.
  const offered = typed || !chosen ? items : [chosen];
  // Nobody expects that a try saves the template, and moves the files of all documents. React Aria stops the
  // event at the field, so this comes before it.
  const keepForm = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && event.target instanceof HTMLInputElement) event.preventDefault();
  };
  return (
    <div className={styles.template} onKeyDownCapture={keepForm}>
      <ChoiceField
        label={text('template-try')}
        hint={text('template-try-hint')}
        value={chosen?.id ?? null}
        onChange={(id) => setChosen(items?.find((item) => item.id === id))}
        items={offered}
        typed={typed}
        onTyped={setTyped}
        search={{ ...search, chosen }}
      />
      {chosen && <Result template={template} document={chosen.id} />}
    </div>
  );
}

/** The name that the server gives, or why there is none. The old one stays until the new one is there. */
function Result({ template, document }: { template: string; document: number }) {
  const { text } = useLanguage();
  const failureText = useFailureText();
  const wanted = template.trim();
  const calm = useCalm(wanted);
  const name = useQuery({ ...templateQuery(calm, document), enabled: calm !== '' });
  const result = () => {
    if (!wanted) return null;
    if (name.isError) return <p className={styles.wrong}>{failureText(name.error)}</p>;
    if (name.data === undefined) return <p>{text('loading')}</p>;
    if (name.data === null) return <p className={styles.wrong}>{text('template-wrong')}</p>;
    if (name.data === '') return <p>{text('template-empty')}</p>;
    return (
      <bdi className={styles.file} dir="ltr" translate="no">
        {name.data}
      </bdi>
    );
  };
  return (
    <div role="status" className={styles.result} aria-busy={calm !== wanted || name.isPlaceholderData}>
      {result()}
    </div>
  );
}

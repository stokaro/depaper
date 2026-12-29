import { useRef, useState } from 'react';
import type { Document } from '../api/client.ts';
import { IconButton } from '../parts/button.tsx';
import { focusContent } from '../parts/focus.ts';
import { MoreIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Action, MenuOf } from '../parts/menu.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormChoices, useManualWorkflows } from './bulk/manual.ts';
import type { ReadOneProps } from './bulk/read-one.tsx';
import { similarAddress } from './list-address.ts';
import { canMail } from './mail.ts';
import type { MailDialogProps } from './mail-dialog.tsx';

const loadMail = async () => (await import('./mail-dialog.tsx')).MailDialog;
const loadRunOne = async () => (await import('./bulk/run-workflow.tsx')).RunOne;
const loadForm = async () => (await import('./bulk/run-zones.tsx')).ReadForm;
const loadReadOne = async () => (await import('./bulk/read-one.tsx')).ReadOne;

/** What nobody needs often. */
export function MoreMenu({
  document,
  mayChange,
  hasDraft,
  isSaving,
}: {
  document: Document;
  mayChange: boolean;
  hasDraft: boolean;
  isSaving: boolean;
}) {
  const { text } = useLanguage();
  const mayMail = canMail(useMyself());
  const actions = useRef<HTMLButtonElement>(null);
  const workflows = useManualWorkflows();
  const forms = useFormChoices();
  const [asks, setAsks] = useState<'mail' | 'read' | 'workflow' | 'zones'>();
  const close = () => setAsks(undefined);
  return (
    <>
      <MenuOf
        aria-label={text('bulk-more')}
        button={<IconButton ref={actions} label={text('bulk-more')} icon={<MoreIcon />} />}
        onAction={(id) => {
          if (id === 'workflow' || id === 'mail' || id === 'zones' || id === 'read') setAsks(id);
        }}
      >
        {mayMail && <Action id="mail">{text('send-by-mail')}</Action>}
        {mayChange && <Action id="read">{text('read-again')}</Action>}
        {mayChange && forms.length > 0 && (
          <Action id="zones" isDisabled={isSaving}>
            {text('zones-run')}
          </Action>
        )}
        {mayChange && workflows.length > 0 && (
          <Action id="workflow" isDisabled={!document.user_access?.share}>
            {text('run-workflow')}
          </Action>
        )}
        <Action id="similar" href={similarAddress(document.id)}>
          {text('find-similar')}
        </Action>
      </MenuOf>
      {asks === 'zones' && (
        <LaterDialog
          load={loadForm}
          document={document}
          choices={mayChange ? forms : []}
          hasDraft={hasDraft}
          isOpen
          onClose={close}
        />
      )}
      {asks === 'workflow' && (
        <LaterDialog load={loadRunOne} document={document} choices={workflows} isOpen onClose={close} />
      )}
      <LaterDialog<ReadOneProps>
        load={loadReadOne}
        document={document}
        isOpen={asks === 'read'}
        onClose={close}
      />
      <LaterDialog<MailDialogProps>
        load={loadMail}
        ids={[document.id]}
        count={1}
        isOpen={asks === 'mail'}
        onClose={close}
        onFocusLost={() => {
          // The dialog can open before the menu has returned focus to its button.
          if (actions.current) actions.current.focus();
          else focusContent();
        }}
      />
    </>
  );
}

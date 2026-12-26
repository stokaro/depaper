import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { useNavigate } from 'react-router';
import { viewsQuery } from '../api/queries.ts';
import { useFields } from '../documents/display.ts';
import type { ListView } from '../documents/list-page.tsx';
import type { Names } from '../documents/names.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { ViewIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Action, ActionLine, MenuOf, MenuPart } from '../parts/menu.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import type { ListPlace } from './use-place.ts';
import { ViewPicture } from './view-picture.tsx';
import styles from './views.module.css';

const loadDialog = async () => (await import('./save-view-dialog.tsx')).SaveViewDialog;

/** Saves the list as a view, and opens the saved ones. */
export function ViewMenu({
  place,
  shown,
  names,
}: {
  place: ListPlace;
  shown: ListView | undefined;
  names: Names;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const navigate = useNavigate();
  const { visible, custom } = useFields();
  const [isOpen, setOpen] = useState(false);
  const [isNaming, setNaming] = useState(false);
  const [canSee, canAdd] = [may(myself, 'view_savedview'), may(myself, 'add_savedview')];
  const { data: views } = useQuery({ ...viewsQuery, enabled: canSee && isOpen });
  if (!canSee && !canAdd) return null;
  const changed = shown?.isChanged === true;
  return (
    <>
      <MenuOf
        aria-label={text('title-saved-views')}
        onOpenChange={setOpen}
        button={
          <ActionButton aria-label={text(changed ? 'views-changed' : 'title-saved-views')}>
            <ViewIcon />
            <span className={styles.word}>{text('views')}</span>
            {changed && <span className={styles.mark} />}
          </ActionButton>
        }
      >
        {changed && shown.save && (
          <Action id="save" isDisabled={shown.save.isDisabled} onAction={shown.save.run}>
            {text('view-save')}
          </Action>
        )}
        {canAdd && (
          <Action id="save-as" onAction={() => setNaming(true)}>
            {text('view-save-as')}
          </Action>
        )}
        {changed && (
          <Action id="back" onAction={() => navigate(`/view/${shown.view.id}`)}>
            {text('view-back-to-saved')}
          </Action>
        )}
        {(canAdd || changed) && canSee && <ActionLine />}
        {canSee && views && views.size > 0 && (
          <MenuPart title={text('open-view')}>
            {[...views.values()].map(({ id, name, icon }) => (
              <Action
                key={id}
                id={`view ${id}`}
                icon={<ViewPicture name={icon} />}
                isName
                onAction={() => navigate(`/view/${id}`)}
              >
                {name}
              </Action>
            ))}
          </MenuPart>
        )}
        {canSee && (
          <Action id="all" onAction={() => navigate('/savedviews')}>
            {text('all-saved-views')}
          </Action>
        )}
      </MenuOf>
      <LaterDialog
        load={loadDialog}
        isOpen={isNaming}
        onClose={() => setNaming(false)}
        place={place}
        view={shown?.view}
        names={names}
        columns={[...visible, ...custom]}
      />
    </>
  );
}

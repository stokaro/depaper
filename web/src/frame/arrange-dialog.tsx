import { useId } from 'react';
import { hideable } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { OrderList } from '../parts/order-list.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { sidebarOrder } from '../views/manage.ts';
import { useShownViews } from '../views/shown-views.ts';
import { ViewPicture } from '../views/view-picture.tsx';
import styles from './arrange-dialog.module.css';

/**
 * Hides entries of the navigation and sorts the saved views in it (#148). Each change is saved at once, and the
 * navigation behind the dialog shows it.
 */
export function ArrangeDialog({
  isOpen,
  onClose,
  onFocusLost,
}: {
  isOpen: boolean;
  onClose: () => void;
  /** For a narrow window, where the menu with the button is gone by then. */
  onFocusLost?: (() => void) | undefined;
}) {
  const { text } = useLanguage();
  const id = useId();
  const myself = useMyself();
  const save = useSaveOnTheSide();
  const hidden = usePreference('sidebar.hidden_items');
  const order = usePreference('saved_views.sidebar_views_sort_order');
  const views = useShownViews('sidebar');
  return (
    <Dialog
      title={text('arrange')}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={<ActionButton onPress={onClose}>{text('close')}</ActionButton>}
    >
      <p>{text('arrange-help')}</p>
      <fieldset className={styles.entries} aria-describedby={`${id}-hint`}>
        <legend>{text('settings-entries')}</legend>
        {hideable(myself).map(({ id, name }) => (
          <CheckField
            key={id}
            label={text(name)}
            value={!hidden.includes(id)}
            onChange={(isVisible) => {
              const others = hidden.filter((one) => one !== id);
              save({ 'sidebar.hidden_items': isVisible ? others : [...others, id] });
            }}
          />
        ))}
        <p id={`${id}-hint`} className={styles.hint}>
          {text('settings-entries-hint')}
        </p>
      </fieldset>
      {views.length > 1 && (
        <section className={styles.views} aria-labelledby={`${id}-order`}>
          <h3 id={`${id}-order`}>{text('arrange-views')}</h3>
          <p className={styles.hint}>{text('arrange-views-help')}</p>
          <OrderList
            label={text('arrange-views')}
            entries={views.map(({ id, name, icon }) => ({
              id,
              title: name,
              picture: <ViewPicture name={icon} />,
            }))}
            onOrder={(next) => save({ 'saved_views.sidebar_views_sort_order': sidebarOrder(next, order) })}
          />
        </section>
      )}
    </Dialog>
  );
}

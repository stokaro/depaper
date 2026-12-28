import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { Tab, TabList, TabPanel, Tabs } from 'react-aria-components';
import { customFieldsQuery, documentQuery } from '../api/queries.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { shownVersion } from '../documents/shown-version.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { MatchingFields } from '../parts/matching-fields.tsx';
import { hasMouse } from '../parts/media.ts';
import { Message, useFailureText } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import type { Sharing, SharingTyped } from '../parts/sharing.ts';
import { SharingFields } from '../parts/sharing-fields.tsx';
import { useUnsaved } from '../parts/unsaved.tsx';
import { newestObjectAccess, newObjectAccess } from '../preferences/new-objects.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { type Area, visible } from './area.ts';
import { Drawing } from './drawing.tsx';
import {
  blank,
  changes,
  create,
  type Form,
  fromPage,
  newZone,
  read,
  sourceOf,
  type Template,
  targetOf,
  withZones,
  type Zone,
} from './form.ts';
import styles from './forms.module.css';
import { addForm, canTurn, changeForm, readForm, refresh } from './requests.ts';
import { Sample, usePicture } from './sample.tsx';
import { targetsOf, Zones } from './zones.tsx';

interface Props {
  stored: Template | undefined;
  isOpen: boolean;
  onClose: () => void;
}

export function Editor({ stored, isOpen, onClose }: Props) {
  const { text } = useLanguage();
  const title = text(stored ? 'edit-ocr-template' : 'new-ocr-template');
  return isOpen ? <Edit stored={stored} title={title} onClose={onClose} /> : null;
}

class Changed extends Error {}

function Edit({
  stored,
  title,
  onClose,
}: {
  stored: Template | undefined;
  title: string;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const clients = useQueryClient();
  const failure = useFailureText();
  const [original] = useState(stored);
  const { preferences } = useApp();
  const [first] = useState(() =>
    original
      ? read(original)
      : { ...blank(myself.user.id), sharing: newObjectAccess(preferences.current(), myself.user.id) },
  );
  const [access, editAccess] = useState<Partial<Sharing>>({});
  const [search, searchFor] = useState<Typed>();
  const [form, setForm] = useState(first);
  const [tab, setTab] = useState('template');
  const [selected, select] = useState(0);
  const [page, show] = useState(1);
  const [asking, ask] = useState(false);
  const [typed, setTyped] = useState<SharingTyped>({});
  const choosing = !!search || Object.values(typed).some((value) => value !== undefined);
  const changed = Object.keys(changes(first, form)).length > 0;
  const forget = useUnsaved(changed || choosing, '/ocr-templates');
  const close = () => {
    forget();
    onClose();
  };
  const fields = useQuery({ ...customFieldsQuery, enabled: may(myself, 'view_customfield') });
  const mayShare = !original || original.user_access?.share === true;
  const people = usePeople(mayShare, [form.sharing], first.sharing.owner);
  const sample = may(myself, 'view_document') ? form.sample_document : null;
  const details = useQuery({ ...documentQuery(sample ?? 0), enabled: sample !== null });
  const pages = details.error ? 1 : Math.max(1, details.data?.page_count ?? 1);
  const version = sample !== null && details.data && !details.error ? shownVersion(details.data) : null;
  const image = usePicture(sample, page, version);
  const size = image.size ?? sourceOf(form);
  const index = selected;
  const zone = form.zones[index];
  const targets = targetsOf(fields.data, text);
  const save = useMutation({
    gcTime: 0,
    mutationFn: async () => {
      if (!original) {
        const usual = await newestObjectAccess(preferences, myself.user.id);
        return addForm(create({ ...form, sharing: { ...usual, ...access } }));
      }
      const latest = await readForm(original.id);
      if (
        latest.updated !== original.updated ||
        !latest.user_access?.change ||
        JSON.stringify(read(latest)) !== JSON.stringify(first)
      )
        throw new Changed();
      const patch = changes(first, form);
      if (!patch.zones) return changeForm(original.id, patch);
      const { zones, source_width, source_height, sample_document } = original;
      return changeForm(original.id, {
        ...patch,
        expected: { zones, source_width, source_height, sample_document },
      });
    },
    onSuccess: () => {
      notify({ kind: 'good', text: text(original ? 'label-saved' : 'label-created', { name: form.name }) });
      close();
    },
    onSettled: () => {
      void refresh(clients);
    },
  });
  const update = (next: Form) => {
    if (save.isPending) return;
    save.reset();
    setForm(next);
  };
  function pick(index: number) {
    select(index);
    const position = form.zones[index]?.page ?? 1;
    show(position === -1 ? pages : position);
    setTab('zones');
  }
  function replace(index: number, value: Zone) {
    const zones = form.zones.map((item, key) => (key === index ? value : item));
    update(withZones(form, zones));
    const next = value.page === -1 ? pages : (value.page ?? 1);
    if (value.page !== form.zones[index]?.page) show(next);
  }
  function add(box: Area) {
    let number = form.zones.length + 1;
    const name = () => text('forms-zone-number', { number }).replace(/[\u2068\u2069]/g, '');
    while (form.zones.some((zone) => zone.name === name())) number++;
    const order = form.zones.reduce((last, item) => Math.max(last, item.order), -1) + 1;
    const next = newZone(name(), size, page, box, Math.min(order, 2147483647));
    const dimensions =
      !original && !form.zones.length ? { source_width: size.width, source_height: size.height } : {};
    update({ ...form, ...dimensions, zones: [...form.zones, next] });
    select(form.zones.length);
    setTab('zones');
  }
  const remove = () => {
    const zones = form.zones.filter((_, key) => index !== key);
    update(withZones(form, zones));
    select(Math.max(0, Math.min(index, zones.length - 1)));
  };
  const requestClose = () => {
    if (!save.isPending) {
      if (changed || choosing) ask(true);
      else close();
    }
  };
  const canSave =
    changed &&
    !choosing &&
    !save.isPending &&
    !!form.name.trim() &&
    (!changes(first, form).zones ||
      form.zones.every((z) => z.name.trim() && (z.target !== 'custom_field' || z.custom_field !== null)));
  const error = save.error;
  const canEnable =
    (!original || canTurn(original, myself.user)) &&
    (myself.user.is_superuser || form.sharing.owner === null || form.sharing.owner === myself.user.id);
  const targetKeys = [...new Set(form.zones.map(targetOf).filter(Boolean))];
  return (
    <>
      <Dialog
        isOpen
        isForm
        isWide
        withPreview
        title={original ? text('edit-ocr-template') : text('new-ocr-template')}
        onClose={requestClose}
        note={
          error && (
            <Message kind="alarm">
              {error instanceof Changed ? text('zones-changed') : detailsOf(error) || failure(error)}
            </Message>
          )
        }
        actions={
          <>
            <ActionButton main isDisabled={!canSave} onPress={() => save.mutate()}>
              {text('save')}
            </ActionButton>
            <ActionButton isDisabled={save.isPending} onPress={requestClose}>
              {text('cancel')}
            </ActionButton>
          </>
        }
      >
        <div className={styles.layout} inert={save.isPending}>
          <Tabs selectedKey={tab} onSelectionChange={(key) => setTab(String(key))} className={styles.side}>
            <TabList aria-label={title} className={styles.tabs}>
              <Tab id="template">{text('zones-template')}</Tab>
              <Tab id="zones">{text('forms-zones')}</Tab>
            </TabList>
            <TabPanel id="template" className={styles.panel}>
              <TextInputField
                label={text('name')}
                value={form.name}
                onChange={(name) => update({ ...form, name })}
                autoFocus={hasMouse()}
              />
              <CheckField
                label={text('forms-enabled')}
                value={canEnable ? form.enabled : original?.owner === form.sharing.owner && original.enabled}
                isReadOnly={!canEnable}
                onChange={(enabled) => update({ ...form, enabled })}
              />
              <MatchingFields
                value={form}
                allowAutomatic={false}
                onChange={(key, value) => update({ ...form, [key]: value })}
              />
              {targetKeys.length > 0 && (
                <fieldset className={styles.group}>
                  <legend>{text('forms-combine')}</legend>
                  <p>{text('forms-combine-help')}</p>
                  {targetKeys.map((field) => (
                    <TextInputField
                      key={field}
                      label={targets.get(field) ?? text('forms-missing', { id: field })}
                      hint={form.zones
                        .filter((zone) => targetOf(zone) === field)
                        .map((zone) => '{' + zone.name + '}')
                        .join(' ')}
                      value={form.combine_formats[field] ?? ''}
                      onChange={(value) =>
                        update({ ...form, combine_formats: { ...form.combine_formats, [field]: value } })
                      }
                    />
                  ))}
                </fieldset>
              )}
              {mayShare && (
                <fieldset className={styles.group}>
                  <legend>{text('access')}</legend>
                  {!original && !('owner' in access) && form.sharing.owner !== myself.user.id && (
                    <Message kind="info">
                      {form.sharing.owner === null
                        ? text('new-without-owner')
                        : text('new-for-other-owner', {
                            reader: myself.user.is_superuser ? 'administrator' : 'user',
                          })}
                    </Message>
                  )}
                  <SharingFields
                    people={people}
                    typed={typed}
                    storedOwner={first.sharing.owner}
                    onTyped={(key, value) => setTyped({ ...typed, [key]: value })}
                    value={form.sharing}
                    onChange={(key, value) => {
                      editAccess({ ...access, [key]: value });
                      update({ ...form, sharing: { ...form.sharing, [key]: value } });
                    }}
                  />
                </fieldset>
              )}
            </TabPanel>
            <TabPanel id="zones" className={styles.panel}>
              <Zones
                form={form}
                index={index}
                select={pick}
                zone={zone}
                page={page}
                pages={pages}
                targets={targets}
                size={size}
                version={image.url && zone && visible(zone.page, page, pages) ? version : null}
                replace={(value) => replace(index, value)}
                add={add}
                remove={remove}
              />
            </TabPanel>
          </Tabs>
          <Sample
            typed={search}
            type={searchFor}
            page={page}
            show={show}
            pages={pages}
            id={sample}
            onChoose={(id) => {
              update({ ...form, sample_document: id });
              show(1);
            }}
            details={details}
            image={image}
          >
            {(pan) => (
              <Drawing
                pan={pan}
                key={String(sample) + '-' + page}
                form={form}
                size={size}
                page={page}
                pages={pages}
                selected={index}
                url={image.url}
                pick={pick}
                add={add}
                setBox={(i, box) => {
                  const zone = form.zones[i];
                  if (zone) replace(i, fromPage(zone, box, size));
                }}
              />
            )}
          </Sample>
        </div>
      </Dialog>
      <RemovalQuestion
        isOpen={asking}
        title={text('unsaved-title')}
        confirm={text('discard')}
        onConfirm={close}
        onClose={() => ask(false)}
      >
        <p>{text('unsaved-reason')}</p>
      </RemovalQuestion>
    </>
  );
}

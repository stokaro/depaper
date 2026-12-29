import { useQuery } from '@tanstack/react-query';
import { Children, createElement, type ReactNode, useMemo } from 'react';
import { api, body } from '../api/client.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './about.module.css';
import { allReleases, project, releasePage, useVersion } from './version.tsx';

const outside = { target: '_blank', rel: 'noopener noreferrer' };
const formatting = new Set([
  'p',
  'ul',
  'ol',
  'li',
  'strong',
  'em',
  'pre',
  'code',
  'blockquote',
  'h2',
  'h3',
  'h4',
  'del',
]);

/** The server filters notes. Rebuild them here too, without copying any attributes. */
function contents(parent: ParentNode, depth: number): ReactNode {
  if (depth > 32) return null;
  const nodes = Array.from(parent.childNodes, (node) => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent;
    if (node.nodeType !== Node.ELEMENT_NODE) return null;
    const element = node as Element;
    const tag = element.localName;
    if (tag === 'br') return <br />;
    if (tag === 'a') {
      const url = URL.parse(element.getAttribute('href') ?? '');
      const title = contents(element, depth + 1);
      return url?.protocol === 'https:' && !url.username && !url.password ? (
        <a href={url.href} {...outside}>
          {title}
        </a>
      ) : (
        title
      );
    }
    if (!formatting.has(tag)) return null;
    const name = tag.startsWith('h') ? 'h4' : tag;
    return createElement(name, null, contents(element, depth + 1));
  });
  return Children.toArray(nodes);
}

function Note({ html }: { html: string }) {
  return useMemo(() => {
    // The template has an inert document. No resource loads and no node enters the page.
    const template = document.createElement('template');
    template.innerHTML = html;
    return contents(template.content, 0);
  }, [html]);
}

function Notes({ build, until, enabled }: { build: string; until: string | undefined; enabled: boolean }) {
  const { text } = useLanguage();
  const notes = useQuery({
    queryKey: ['release-notes', build, until],
    queryFn: async () => {
      const { releases } = body(
        await api.GET('/api/release_notes/', {
          params: { query: { since: '0.0.0', ...(until && { until }) } },
        }),
      );
      return releases;
    },
    enabled,
    staleTime: (query) => (query.state.data?.length ? 12 * 60 * 60 * 1000 : 0),
    retry: false,
  });
  const releases = notes.data ?? [];
  const installed = (version: string) => version.replace(/^v/, '') === build.replace(/^v/, '');
  // The range stops after 30 releases. An older installation can still ask for its own notes.
  const needsOwn = releases.length === 30 && !releases.some((item) => installed(item.version));
  const own = useQuery({
    queryKey: ['installed-release', build],
    queryFn: async () => body(await api.GET('/api/release_notes/')).releases,
    enabled: enabled && needsOwn,
    staleTime: (query) => (query.state.data?.length ? 12 * 60 * 60 * 1000 : 0),
    retry: false,
  });
  if (!enabled || notes.isPending) return <p role="status">{text('loading')}</p>;
  if (!releases.length) return <p role="status">{text('release-empty')}</p>;
  const older = needsOwn && own.data?.find((item) => installed(item.version));
  return (older ? [...releases, older] : releases).map((release) => (
    <section key={release.version} className={styles.release}>
      <h3>
        <a href={releasePage(release.version)} {...outside}>
          {release.version}
        </a>
        {installed(release.version) && <span className={styles.current}>{text('release-installed')}</span>}
      </h3>
      {release.name && release.name !== release.version && (
        <p>
          <strong>{release.name}</strong>
        </p>
      )}
      <Note html={release.body_html} />
    </section>
  ));
}

export function About({
  isOpen,
  onClose,
  onFocusLost,
}: {
  isOpen: boolean;
  onClose: () => void;
  onFocusLost: (() => void) | undefined;
}) {
  const { build, choice, checking, update } = useVersion();
  const { text } = useLanguage();
  const { preferences } = useApp();
  const { settings } = useMyself();
  const save = useSaveOnTheSide();
  const decide = (enabled: boolean) => save({ 'update_checking.enabled': enabled });
  return (
    <Dialog
      title={text('release-about')}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={<ActionButton onPress={onClose}>{text('close')}</ActionButton>}
    >
      <div className={styles.about}>
        <p>
          <strong>{text('version', { version: build })}</strong>
          {typeof settings.version === 'string' && (
            <span className={styles.compatibility}>
              {text('release-compatibility', { version: settings.version })}
            </span>
          )}
        </p>
        {choice === null && preferences.canSave ? (
          <div className={styles.choice}>
            <h3>{text('release-check')}</h3>
            <p>{text('updates-reason')}</p>
            <div className={styles.links}>
              <ActionButton onPress={() => decide(true)}>{text('yes')}</ActionButton>
              <ActionButton onPress={() => decide(false)}>{text('no')}</ActionButton>
            </div>
          </div>
        ) : choice ? (
          <Notes build={build} until={update} enabled={isOpen && !checking} />
        ) : (
          <p>{text(preferences.canSave ? 'release-off' : 'view-shelf-not-saved')}</p>
        )}
        <div className={styles.links}>
          <a href={allReleases} {...outside}>
            {text('release-all')}
          </a>
          <a href={`${project}/issues`} {...outside}>
            {text('release-support')}
          </a>
          <a href={project} {...outside}>
            {text('release-source')}
          </a>
        </div>
      </div>
    </Dialog>
  );
}

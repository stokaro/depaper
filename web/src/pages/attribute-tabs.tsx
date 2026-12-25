import { NavLink } from 'react-router';
import { Tabs } from '../parts/tabs.tsx';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { isOpen, pages } from './table.ts';

const { path: base = '', parts = [] } = pages.find(({ path }) => path === 'attributes') ?? {};

/** Whether the page at this part of the address is one of the tabs. */
export const isAttributePart = (path: string): boolean => parts.some((part) => part.path === path);

/** The lists of tags, correspondents and all other attributes that this user may see. */
export function AttributeTabs() {
  const { text } = useLanguage();
  const myself = useMyself();
  return (
    <Tabs label={text('title-attributes')}>
      {parts
        .filter((part) => isOpen(part, myself))
        .map(({ path, name }) => (
          <NavLink key={path} to={`/${base}/${path}`}>
            {text(name)}
          </NavLink>
        ))}
    </Tabs>
  );
}

import { describe, expect, it } from 'vitest';
import { dialogsIn } from './dialogs.ts';

const file = (jsx: string, more = '') =>
  `import { Dialog } from '../parts/dialog.tsx';\n${more}\nexport const Part = () => ${jsx};`;

describe('the search for dialogs', () => {
  it.each([
    [`<Dialog title={text('print')} isOpen>{all}</Dialog>`, ['print']],
    // A sign > in front of the title.
    [`<Dialog isOpen onClose={() => close(1 > 2)} title={text('print')} actions={<b />} />`, ['print']],
    [
      `<>{isNew && <Dialog title={isTag ? text('new-tag') : text('new-type')} />}</>`,
      ['new-tag', 'new-type'],
    ],
    [`<Dialog title={text('unsaved', { count: 1 })} />`, ['unsaved']],
  ])('finds the title of %s', (jsx, titles) => {
    expect(dialogsIn(file(jsx))).toEqual({ titles, unclear: [], hasOwn: false });
  });

  it('finds the titles in a table of the same file', () => {
    const table = `const kinds = { tag: { title: 'new-tag' }, type: { title: 'new-type' } };`;
    const { titles } = dialogsIn(file('<Dialog isOpen title={text(kinds[kind].title)} />', table));
    expect(titles).toEqual(['new-tag', 'new-type']);
  });

  it('finds a dialog with another name', () => {
    const code = `import { Dialog as Question } from './dialog.tsx';\nconst a = <Question title={text('print')} />;`;
    expect(dialogsIn(code).titles).toEqual(['print']);
  });

  it.each([
    ['RemovalQuestion', '../parts/removal-question.tsx'],
    ['AccountDialogFrame', './dialog-frame.tsx'],
  ])('finds a %s that is built on it', (name, file) => {
    const code = `import { ${name} } from '${file}';\nconst a = <${name} title={text('print')} />;`;
    expect(dialogsIn(code).titles).toEqual(['print']);
  });

  it('says where it cannot read a title', () => {
    for (const jsx of [
      '<Dialog title={title} />',
      '<Dialog isOpen {...rest} />',
      '<Dialog title={text(id)} />',
    ])
      expect(dialogsIn(file(jsx)).unclear, jsx).toEqual(['3: Dialog']);
  });

  it('knows a dialog of React Aria from one of Depaper', () => {
    const code = `import { Dialog, Popover } from 'react-aria-components';\nconst a = <Popover><Dialog /></Popover>;`;
    expect(dialogsIn(code)).toEqual({ titles: [], unclear: [], hasOwn: true });
    expect(dialogsIn(file('<Dialog title={text("print")} />')).hasOwn).toBe(false);
  });
});

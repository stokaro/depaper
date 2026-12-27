import type { Page, Route } from '@playwright/test';
import {
  asUser,
  comeBack,
  expect,
  modKey,
  ownTrash,
  test,
  trashRights,
  withoutLiveConnection,
} from './test.ts';

const rows = (page: Page) => page.getByRole('row', { name: /Old letter/ });
const row = (page: Page, number: number) =>
  page.getByRole('row', { name: new RegExp(`Old letter ${number}\\b`) });
const question = (page: Page) => page.getByRole('alertdialog', { name: 'Delete for good?' });
const confirm = (page: Page) => question(page).getByRole('button', { name: 'Delete for good' });
const emptyButton = (page: Page) => page.getByRole('button', { name: 'Empty the trash' });
/** The line below the list. */
const line = (page: Page, text: RegExp) => page.locator('main').getByRole('status').filter({ hasText: text });
const notice = (page: Page, text: RegExp) => page.getByRole('alertdialog').filter({ hasText: text });

/** A press on the box of a row. The real one is not visible. */
const choose = (page: Page, number: number) => row(page, number).locator('label').click();
const chooseAll = (page: Page) =>
  page
    .getByRole('checkbox', { name: 'Select all rows of the page' })
    .locator('xpath=ancestor::label')
    .click();

/** Goes to the last button of a row. The table is one stop for Tab, and the arrows go on from there. */
async function goToDelete(page: Page, number: number) {
  await row(page, 1).focus();
  for (let at = 1; at < number; at += 1) await page.keyboard.press('ArrowDown');
  await expect(row(page, number)).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  const button = row(page, number).getByRole('button', { name: /^Delete/ });
  await expect(button).toBeFocused();
  return button;
}

/** Somebody else works with the same trash. */
const elsewhere = async (page: Page, action: 'restore' | 'empty', documents: number[]) => {
  const answer = await page.request.post('api/trash/', { data: { action, documents } });
  expect(answer.ok()).toBe(true);
};

/** Notes the changes that the page sends. With `answer`, they do not go to the server by themselves. */
const changesOf = async (page: Page, answer: (route: Route, count: number) => Promise<void>) => {
  const sent: { action: string; documents?: number[] }[] = [];
  await page.route(/\/api\/trash\/(?:restore\/)?$/, async (route) => {
    const data = route.request().postDataJSON();
    sent.push({ action: 'restore', ...data });
    await answer(route, sent.length);
  });
  return sent;
};
const pass = (route: Route) => route.continue();

test('shows what was deleted last at first, and how long it stays', async ({ page }) => {
  await ownTrash(page, 31);
  await page.goto('trash');
  await expect(line(page, /^\W*31\W* documents$/)).toBeVisible();
  await expect(rows(page)).toHaveCount(25);
  await expect(rows(page).first()).toContainText('Old letter 1');
  await expect(row(page, 1)).toContainText(/30\W* days left/);
  await page.getByRole('group', { name: 'Pages of the list' }).getByRole('button', { name: 'Next' }).click();
  await expect(page).toHaveURL(/\/trash\?page=2$/);
  await expect(rows(page)).toHaveCount(6);
  await expect(row(page, 30)).toContainText('Less than a day left');
  await expect(row(page, 31)).toContainText('Goes with the next clean-up');
});

test('does not promise an end when the server does not empty the trash', async ({ page }) => {
  await ownTrash(page, 2, { ofServer: { trash_cleanup_enabled: false } });
  await page.goto('trash');
  await expect(page.getByText('The server does not do that by itself.')).toBeVisible();
  await expect(rows(page)).toHaveCount(2);
  await expect(page.getByText(/days? left|clean-up/)).toHaveCount(0);
});

test('a restored document opens from the notice, with its tags and fields', async ({ page }) => {
  const first = await ownTrash(page, 3);
  await page.goto('trash');
  await row(page, 2)
    .getByRole('button', { name: /^Restore/ })
    .click();
  await expect(rows(page)).toHaveCount(2);
  await expect(line(page, /^\W*2\W* documents$/)).toBeVisible();
  await notice(page, /^Restored: \W*Old letter 2/)
    .getByRole('link', { name: /^Open \W*Old letter 2/ })
    .click();
  await expect(page).toHaveURL(new RegExp(`/documents/${first + 1}/details$`));
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Old letter 2');
  await expect(page.getByRole('row', { name: 'Inbox' })).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Contract number' })).toHaveValue('K-2');
});

test('a single version says so, and its document opens after the restore', async ({ page }) => {
  const first = await ownTrash(page, 2);
  await page.route('**/api/trash/?*', async (route) => {
    const answer = await (await route.fetch()).json();
    const version = answer.results.find(({ id }: { id: number }) => id === first);
    if (version) Object.assign(version, { root_document: 12, original_file_name: 'signed.pdf' });
    await route.fulfill({ json: answer });
  });
  await page.goto('trash');
  await expect(row(page, 1)).toContainText(/A version of this document: \W*signed\.pdf/);
  await emptyButton(page).click();
  await expect(question(page)).toContainText(/2\W* documents disappear/);
  await expect(question(page)).toContainText(/1\W* of them is only a version. Its document stays./);
  await page.keyboard.press('Escape');
  await row(page, 1)
    .getByRole('button', { name: /^Delete/ })
    .click();
  await expect(question(page)).toContainText(/A version of \W*Old letter 1\W* disappears/);
  await page.keyboard.press('Escape');
  await row(page, 1)
    .getByRole('button', { name: /^Restore/ })
    .click();
  const link = notice(page, /^Restored: a version of/).getByRole('link');
  await expect(link).toHaveAttribute('href', /\/documents\/12\/details$/);
});

test('a trash with nothing but versions never says that a document goes', async ({ page }) => {
  await ownTrash(page, 3);
  await page.route('**/api/trash/?*', async (route) => {
    const answer = await (await route.fetch()).json();
    for (const entry of answer.results) entry.root_document = 12;
    await route.fulfill({ json: answer });
  });
  await page.goto('trash');
  await choose(page, 1);
  await choose(page, 2);
  const tools = page.getByRole('group', { name: 'Selected documents' });
  await tools.getByRole('button', { name: 'Restore' }).click();
  await expect(notice(page, /^\W*2\W* versions restored/)).toBeVisible();
  await expect(rows(page)).toHaveCount(1);
  await emptyButton(page).click();
  await expect(question(page)).toContainText(/1\W* version disappears with its file. Its document stays./);
  await expect(question(page)).not.toContainText(/document disappears|only a version/);
  await confirm(page).click();
  await expect(notice(page, /^\W*1\W* version deleted for good/)).toBeVisible();
});

test('two presses at the same moment are one work', async ({ page }) => {
  await ownTrash(page, 2);
  const sent = await changesOf(page, pass);
  await page.goto('trash');
  await expect(rows(page)).toHaveCount(2);
  // The page has no time to disable the second button.
  await page.evaluate(() => {
    for (const button of document.querySelectorAll<HTMLElement>('button[aria-label^="Restore "]'))
      button.click();
  });
  await expect(notice(page, /^Restored: \W*Old letter 1/)).toBeVisible();
  await expect(rows(page)).toHaveCount(1);
  expect(sent).toHaveLength(1);
});

test('the buttons wait for the new list', async ({ page }) => {
  await ownTrash(page, 3);
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await changesOf(page, async (route) => {
    await route.continue();
    await page.route('**/api/trash/?*', async (other) => {
      await held;
      await other.continue();
    });
  });
  await page.goto('trash');
  const restore = row(page, 3).getByRole('button', { name: /^Restore/ });
  await row(page, 1)
    .getByRole('button', { name: /^Restore/ })
    .click();
  // The server has done it, and the row is still there.
  await expect(notice(page, /^Restored: \W*Old letter 1/)).toBeVisible();
  await expect(rows(page)).toHaveCount(3);
  await expect(restore).toHaveAttribute('aria-disabled', 'true');
  await expect(emptyButton(page)).toHaveAttribute('aria-disabled', 'true');
  release();
  await expect(rows(page)).toHaveCount(2);
  await expect(restore).not.toHaveAttribute('aria-disabled', 'true');
  await expect(emptyButton(page)).not.toHaveAttribute('aria-disabled', 'true');
});

test('two chosen documents go for good after a question, and a third one stays', async ({ page }) => {
  const first = await ownTrash(page, 3);
  const sent = await changesOf(page, pass);
  await page.goto('trash');
  const tools = page.getByRole('group', { name: 'Selected documents' });
  await expect(tools.getByRole('button', { name: 'Delete for good' })).toHaveAttribute(
    'aria-disabled',
    'true',
  );
  await choose(page, 1);
  await choose(page, 3);
  await expect(line(page, /^\W*2\W* of \W*3\W* selected$/)).toBeVisible();
  await tools.getByRole('button', { name: 'Delete for good' }).click();
  await expect(question(page)).toContainText(/2\W* documents disappear/);
  await expect(question(page)).toContainText('Nobody can undo this.');
  await confirm(page).click();
  await expect(notice(page, /^\W*2\W* documents deleted for good/)).toBeVisible();
  await expect(rows(page)).toHaveCount(1);
  await expect(row(page, 2)).toBeVisible();
  // Nothing is chosen anymore.
  await expect(line(page, /^\W*1\W* document$/)).toBeVisible();
  expect(sent).toEqual([{ action: 'empty', documents: [first, first + 2] }]);
});

test('the selection has only rows of this page', async ({ page }) => {
  await ownTrash(page, 30);
  await page.goto('trash');
  await chooseAll(page);
  await expect(line(page, /^\W*25\W* of \W*30\W* selected$/)).toBeVisible();
  await page.goto('trash?page=2');
  await expect(rows(page)).toHaveCount(5);
  await chooseAll(page);
  await expect(line(page, /^\W*5\W* of \W*30\W* selected$/)).toBeVisible();
  await page.keyboard.press(`${await modKey(page)}+ArrowLeft`);
  await expect(rows(page)).toHaveCount(25);
  await expect(line(page, /^\W*30\W* documents$/)).toBeVisible();
});

test('one Enter too much deletes nothing', async ({ page }) => {
  await ownTrash(page, 2);
  const sent = await changesOf(page, pass);
  await page.goto('trash');
  const opener = await goToDelete(page, 1);
  await page.keyboard.press('Enter');
  await expect(question(page)).toBeVisible();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Space');
  await expect(question(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(question(page)).toHaveCount(0);
  await expect(opener).toBeFocused();
  expect(sent).toEqual([]);
});

test('the keyboard goes on beside a row that is gone', async ({ page }) => {
  await ownTrash(page, 3);
  await page.goto('trash');
  await goToDelete(page, 2);
  await page.keyboard.press('Enter');
  await expect(question(page)).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(confirm(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows(page)).toHaveCount(2);
  await expect
    .poll(() => page.evaluate(() => document.activeElement?.closest('main table') !== null))
    .toBe(true);
});

test('the keyboard goes on in the page after the last document', async ({ page }) => {
  await ownTrash(page, 1);
  await page.goto('trash');
  await goToDelete(page, 1);
  await page.keyboard.press('Enter');
  await expect(question(page)).toBeVisible();
  await confirm(page).press('Enter');
  await expect(page.getByText('The trash is empty.')).toBeVisible();
  await expect(page.locator('#content')).toBeFocused();
});

test.describe('"Empty the trash"', () => {
  test.describe('on a page that is gone then', () => {
    test.use({ expectedMessages: [/status of 404/] });
    test('is about all pages', async ({ page }) => {
      await ownTrash(page, 30);
      await page.goto('trash?page=2');
      await emptyButton(page).click();
      await expect(question(page)).toContainText(/30\W* documents disappear/);
      await confirm(page).click();
      await expect(notice(page, /^\W*30\W* documents deleted for good/)).toBeVisible();
      await expect(page.getByText('The trash is empty.')).toBeVisible();
      await expect(emptyButton(page)).toHaveCount(0);
    });
  });

  test('leaves a document that comes after the question', async ({ page }) => {
    const first = await ownTrash(page, 3);
    await elsewhere(page, 'restore', [first]);
    await page.goto('trash');
    await emptyButton(page).click();
    await expect(question(page)).toContainText(/2\W* documents disappear/);
    expect((await page.request.delete(`api/documents/${first}/`)).ok()).toBe(true);
    // The page behind the question shows it, and the question is still about the same two.
    await expect(page.locator('tr', { hasText: 'Old letter' })).toHaveCount(3);
    await expect(question(page)).toContainText(/2\W* documents disappear/);
    await confirm(page).click();
    await expect(notice(page, /^\W*2\W* documents deleted for good/)).toBeVisible();
    await expect(rows(page)).toHaveCount(1);
    await expect(row(page, 1)).toBeVisible();
  });

  test.describe('and a refusal', () => {
    test.use({ expectedMessages: [/status of 400/] });

    test('deletes nothing when somebody has restored one of them', async ({ page }) => {
      const first = await ownTrash(page, 3);
      await page.goto('trash');
      await emptyButton(page).click();
      await expect(question(page)).toBeVisible();
      await elsewhere(page, 'restore', [first]);
      await confirm(page).click();
      await expect(notice(page, /^Nothing was deleted, because the trash has changed/)).toBeVisible();
      await expect(rows(page)).toHaveCount(2);
      await emptyButton(page).click();
      await expect(question(page)).toContainText(/2\W* documents disappear/);
    });

    test('in the middle says what is gone already', async ({ page }) => {
      const first = await ownTrash(page, 450);
      const sent = await changesOf(page, async (route, count) => {
        if (count === 2) await elsewhere(page, 'restore', [first + 300]);
        await route.continue();
      });
      await page.goto('trash');
      await emptyButton(page).click();
      await expect(question(page)).toContainText(/450\W* documents disappear/);
      await confirm(page).click();
      await expect(
        notice(page, /^\W*200\W* of \W*450\W* documents are deleted for good. The rest was not deleted/),
      ).toBeVisible();
      await expect(line(page, /^\W*249\W* documents$/)).toBeVisible();
      expect(sent.map(({ documents }) => documents?.length)).toEqual([200, 200]);
    });
  });

  test('goes on while the user looks at another page', async ({ page }) => {
    await ownTrash(page, 450);
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await changesOf(page, async (route, count) => {
      if (count === 2) await held;
      await route.continue();
    });
    await page.goto('trash');
    await emptyButton(page).click();
    await confirm(page).click();
    await expect(line(page, /^\W*200\W* of \W*450\W* deleted for good$/)).toBeVisible();
    await expect(page.getByRole('progressbar', { name: 'Progress of the deletion' })).toHaveAttribute(
      'aria-valuenow',
      '200',
    );
    await expect(emptyButton(page)).toHaveAttribute('aria-disabled', 'true');
    const navigation = page.getByRole('navigation', { name: 'Main navigation' });
    await navigation.getByRole('link', { name: 'Dashboard' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible();
    await navigation.getByRole('link', { name: 'Trash' }).click();
    // The page still knows about it.
    await expect(page.getByRole('progressbar', { name: 'Progress of the deletion' })).toBeVisible();
    await navigation.getByRole('link', { name: 'Dashboard' }).click();
    release();
    await expect(notice(page, /^\W*450\W* documents deleted for good/)).toBeVisible();
  });
});

test.describe('"Restore all"', () => {
  const restoring = (page: Page) => page.getByRole('alertdialog', { name: 'Restore everything?' });

  test('leaves out what the user may not restore', async ({ page }) => {
    const first = await ownTrash(page, 3);
    await page.route('**/api/trash/?*', async (route) => {
      const answer = await (await route.fetch()).json();
      const fixed = answer.results.find(({ id }: { id: number }) => id === first + 1);
      // It is there only if the page has asked for the rights.
      if (fixed.user_access) fixed.user_access.delete = false;
      await route.fulfill({ json: answer });
    });
    const sent = await changesOf(page, pass);
    await page.goto('trash');
    await page.getByRole('button', { name: 'Restore all' }).click();
    await expect(restoring(page)).toContainText(/^Restore everything\?\W*2\W* documents come back/);
    await restoring(page).getByRole('button', { name: 'Restore' }).click();
    await expect(notice(page, /^\W*2\W* documents restored/)).toBeVisible();
    expect(sent.map(({ action, documents }) => [action, documents?.toSorted()])).toEqual([
      ['restore', [first, first + 2]],
    ]);
    await expect(rows(page)).toHaveCount(1);
  });

  test('restores all pages in one task that survives closing the tab', async ({ page }) => {
    await ownTrash(page, 999);
    // The server only takes the task. It does the work when the tab is closed, so the trash stays full until then.
    const sent = await changesOf(page, (route) => route.fulfill({ json: { id: 1, task_id: 'restore-1' } }));
    await page.route('**/api/trash/restore/*/', (route) =>
      route.fulfill({ json: { status: 'pending', result: {} } }),
    );
    await page.goto('trash');
    await page.getByRole('button', { name: 'Restore all' }).click();
    await expect(restoring(page)).toContainText(/^Restore everything\?\W*999\W* documents come back/);
    await restoring(page).getByRole('button', { name: 'Restore' }).click();
    await expect(notice(page, /The restore continues if you close this tab/)).toBeVisible();
    await expect(emptyButton(page)).toHaveAttribute('aria-disabled', 'true');
    expect(sent.map(({ action, documents }) => [action, documents?.length])).toEqual([['restore', 999]]);
    const browser = page.context();
    const address = page.url();
    const dialogs: string[] = [];
    page.on('dialog', async (dialog) => {
      dialogs.push(dialog.type());
      await dialog.accept();
    });
    await page.close({ runBeforeUnload: true });
    const data = { documents: sent[0]?.documents };
    expect((await browser.request.post('api/trash/restore/', { data })).ok()).toBe(true);
    const next = await browser.newPage();
    await next.goto(address);
    await expect(next.getByText('The trash is empty.')).toBeVisible();
    expect(dialogs).toEqual([]);
    await next.close();
  });
});

test.describe('an answer that gets lost', () => {
  test.use({ expectedMessages: [/./] });

  for (const [name, restores] of [
    ['a restore', true],
    ['a deletion', false],
  ] as const) {
    test(`of ${name} is neither a success nor a failure`, async ({ page }) => {
      await ownTrash(page, 3);
      await changesOf(page, async (route) => {
        await route.fetch();
        await route.abort('connectionreset');
      });
      await page.goto('trash');
      await row(page, 2)
        .getByRole('button', { name: restores ? /^Restore/ : /^Delete/ })
        .click();
      if (!restores) await confirm(page).click();
      await expect(notice(page, /^The server did not answer, so nobody knows yet/)).toBeVisible();
      // The list has the truth.
      await expect(rows(page)).toHaveCount(2);
      await expect(row(page, 2)).toHaveCount(0);
      await expect(page.getByText(/^(?:Restored|Deleted for good): /)).toHaveCount(0);
    });
  }
});

test.describe('an error of the server', () => {
  test.use({ expectedMessages: [/status of 50[07]/] });

  for (const [name, restores, nothing] of [
    ['a restore', true, /^Nothing was restored\. The disk of the server is full\./],
    ['a deletion', false, /^Nothing was deleted\. The disk of the server is full\./],
  ] as const) {
    const act = async (page: Page) => {
      await page.goto('trash');
      await row(page, 2)
        .getByRole('button', { name: restores ? /^Restore/ : /^Delete/ })
        .click();
      if (!restores) await confirm(page).click();
    };

    test(`with a full disk is a refusal of ${name}`, async ({ page }) => {
      await ownTrash(page, 3);
      await changesOf(page, (route) =>
        route.fulfill({ status: 507, json: { detail: 'The server has no space left for this change.' } }),
      );
      await act(page);
      await expect(notice(page, nothing)).toBeVisible();
      await expect(rows(page)).toHaveCount(3);
    });

    test(`during ${name} leads to the new list`, async ({ page }) => {
      await ownTrash(page, 3);
      await changesOf(page, async (route) => {
        await route.fetch();
        await route.fulfill({ status: 500, json: { detail: 'x' } });
      });
      await act(page);
      const message = notice(page, /^The server had an error during the (?:restore|deletion)\. The list was/);
      await expect(message).toBeVisible();
      await expect(rows(page)).toHaveCount(2);
      await expect(row(page, 2)).toHaveCount(0);
    });
  }

  test('says so when the list does not come again either', async ({ page }) => {
    await ownTrash(page, 3);
    await changesOf(page, async (route) => {
      await page.route('**/api/trash/?*', (other) => other.fulfill({ status: 500, json: {} }));
      await route.fulfill({ status: 500, json: {} });
    });
    await page.goto('trash');
    await row(page, 2)
      .getByRole('button', { name: /^Restore/ })
      .click();
    await expect(
      notice(page, /^The server had an error during the restore\. The list could not be loaded again/),
    ).toBeVisible();
  });
});

test.describe('the work of somebody else', () => {
  test('appears through the live connection', async ({ page }) => {
    const first = await ownTrash(page, 3);
    await page.goto('trash');
    await choose(page, 1);
    await choose(page, 2);
    await elsewhere(page, 'restore', [first]);
    // Before the page would ask by itself.
    await expect(rows(page)).toHaveCount(2, { timeout: 12_000 });
    // The other one is still chosen.
    await expect(line(page, /^\W*1\W* of \W*2\W* selected$/)).toBeVisible();
  });

  test('appears without a message too', async ({ page }) => {
    await page.clock.install();
    await withoutLiveConnection(page);
    const first = await ownTrash(page, 3);
    await page.goto('trash');
    await expect(rows(page)).toHaveCount(3);
    await elsewhere(page, 'empty', [first + 1]);
    await page.clock.runFor(21_000);
    await expect(rows(page)).toHaveCount(2);
    await expect(row(page, 2)).toHaveCount(0);
  });
});

test('a user can hide the entry of the trash, and its address still opens it', async ({ page }) => {
  await ownTrash(page, 1, { permissions: [...trashRights, 'change_uisettings', 'add_uisettings'] });
  await page.goto('settings');
  const entry = page
    .getByRole('navigation', { name: 'Main navigation' })
    .getByRole('link', { name: 'Trash' });
  await expect(entry).toBeVisible();
  const box = page.getByRole('checkbox', { name: 'Trash', exact: true });
  await expect(box).toBeChecked();
  await box.press('Space');
  await expect(entry).toHaveCount(0);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: /^Saved\.$/ })).toBeVisible();
  await page.goto('trash');
  await expect(rows(page)).toHaveCount(1);
  await expect(entry).toHaveCount(0);
  // The delay is a value of the server in the same object, and the save has not touched it.
  await expect(page.getByText(/stays here for \W*30\W* days/)).toBeVisible();
});

test.describe('the rights', () => {
  test.use({ expectedMessages: [/status of 403/] });

  for (const missing of ['view_document', 'delete_document']) {
    test(`without ${missing} lead to the dashboard with a message`, async ({ page }) => {
      await asUser(page, { permissions: trashRights.filter((right) => right !== missing) });
      await page.goto('trash');
      await expect(page).toHaveURL(/\/dashboard$/);
      await expect(
        page.getByText(/You do not have the right to open this page: .Trash/).first(),
      ).toBeVisible();
      const navigation = page.getByRole('navigation', { name: 'Main navigation' });
      await expect(navigation.getByRole('link', { name: 'Trash' })).toHaveCount(0);
    });
  }

  test('that end for the documents take "Empty the trash" away too', async ({ page }) => {
    await ownTrash(page, 2);
    let isTaken = false;
    await page.route('**/api/trash/?*', async (route) => {
      const answer = await (await route.fetch()).json();
      if (isTaken) for (const { user_access } of answer.results) user_access.delete = false;
      await route.fulfill({ json: answer });
    });
    await page.goto('trash');
    await emptyButton(page).focus();
    isTaken = true;
    await comeBack(page);
    await expect(
      page.getByText('You do not have the right to restore or delete these documents.'),
    ).toBeVisible();
    await expect(page.locator('main').getByRole('button', { name: /^(?:Restore|Delete|Empty)/ })).toHaveCount(
      0,
    );
    await expect(rows(page)).toHaveCount(2);
    await expect(page.locator('#content')).toBeFocused();
  });

  test('that end while the page is open take the actions away', async ({ page }) => {
    await ownTrash(page, 2);
    await page.goto('trash');
    await expect(rows(page)).toHaveCount(2);
    const { id } = (await (await page.request.get('api/trash/')).json()).results[0];
    const reader = Math.floor(id / 1000);
    await asUser(page, {
      id: reader,
      permissions: trashRights.filter((right) => right !== 'delete_document'),
    });
    await row(page, 1)
      .getByRole('button', { name: /^Restore/ })
      .click();
    await expect(notice(page, /^Nothing was restored\./)).toBeVisible();
    await expect(
      page.getByText('You do not have the right to restore or delete these documents.'),
    ).toBeVisible();
    await expect(page.locator('main').getByRole('button', { name: /^(?:Restore|Delete|Empty)/ })).toHaveCount(
      0,
    );
    await expect(rows(page)).toHaveCount(2);
  });
});

import { randomBytes } from 'node:crypto';
import { expect, test } from '@playwright/test';
import { Archive } from './archive.ts';

const base = 'http://localhost:9480';

test('the top search finds a visible tag, edits it and opens the filtered list', async ({
  page,
  request,
}) => {
  const archive = await Archive.open(page, request, base);
  const name = `Gull${randomBytes(4).toString('hex')}`;
  const tag = await archive.createTag(name);
  await page.goto(`${base}/dashboard`);
  await expect(page.getByRole('heading', { name: 'Dashboard', level: 1 })).toBeVisible();
  await page.keyboard.press('/');
  const field = page.getByRole('searchbox', { name: 'Search the archive' });
  await expect(field).toBeFocused();
  await field.fill(name);
  await page.getByRole('link', { name: new RegExp(`Edit.*${name}`) }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit the tag' });
  const entry = dialog.getByRole('textbox', { name: 'Name' });
  await entry.focus();
  await entry.fill(`${name} renamed`);
  await dialog.getByRole('button', { name: 'Save' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page).toHaveURL(/\/dashboard$/);
  await expect(page.getByRole('link', { name: `${name} renamed`, exact: true })).toBeVisible();
  await page.getByRole('link', { name: `${name} renamed`, exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/documents\\?tags__id__all=${tag}$`));
});

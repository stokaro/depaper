import { asUser, expect, ownArchive, test } from './test.ts';

const chat = /\/api\/documents\/chat\/$/;
const name = 'Ask about documents';

test('chat needs both the language model and separate permission', async ({ page }) => {
  let calls = 0;
  await page.route(chat, (route) => {
    calls++;
    return route.abort();
  });
  await asUser(page, { ofServer: { ai_enabled: true } });
  await page.goto('dashboard');
  await expect(page.getByRole('banner')).toBeVisible();
  await expect(page.getByRole('button', { name })).toHaveCount(0);
  expect(calls).toBe(0);
});

test('ask about documents with the keyboard, read sources and clear the panel', async ({ page }) => {
  await ownArchive(page);
  await page.request.patch('api/documents/12/', { data: { tags: [] } });
  await asUser(page, { ofServer: { ai_enabled: true, ai_chat_enabled: true } });
  const requests: unknown[] = [];
  await page.route(chat, (route) => {
    requests.push(route.request().postDataJSON());
    const references = [
      { id: 12, title: 'First invoice' },
      { id: 13, title: 'Second invoice' },
      { id: 14, title: 'Last invoice' },
    ];
    return route.fulfill({
      contentType: 'text/event-stream',
      body:
        '**April** <img src="/no-picture"> ![photo](/no-picture) [wrong](javascript:bad)\n\n__PAPERLESS_CHAT_METADATA__' +
        JSON.stringify({ references }),
    });
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('documents/12/details');
  const control = page.getByRole('button', { name });
  await control.press('Enter');
  const panel = page.getByRole('dialog', { name });
  const field = panel.getByRole('textbox');
  await expect(field).toBeFocused();
  await expect(panel.getByText('This document', { exact: true })).toBeVisible();
  await expect(panel.getByText(/both services/)).toBeVisible();
  await field.fill('When?');
  await field.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  expect(requests).toEqual([]);
  await field.press('Enter');
  await expect(panel.getByRole('link', { name: 'First invoice' })).toHaveAttribute(
    'href',
    /documents\/12\/details$/,
  );
  expect(requests).toEqual([{ q: 'When?', document_id: 12 }]);
  await expect(panel.locator('strong').filter({ hasText: 'April' })).toBeVisible();
  await expect(panel.locator('img')).toHaveCount(0);
  await expect(panel.locator('a[href^="javascript:"]')).toHaveCount(0);
  await expect(panel.getByText(/__PAPERLESS/)).toHaveCount(0);
  await expect(panel.getByRole('link', { name: 'Last invoice' })).toHaveCount(0);
  await panel.getByRole('button', { name: 'Show all sources' }).click();
  await expect(panel.getByRole('link', { name: 'Last invoice' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(control).toBeFocused();
  await control.click();
  await panel.getByRole('button', { name: 'Clear chat' }).click();
  await expect(panel.getByText('When?')).toHaveCount(0);
  await expect(field).toBeFocused();
  await page.keyboard.press('Escape');
  await page.goto('dashboard');
  await control.click();
  await expect(panel.getByText('All documents you can view', { exact: true })).toBeVisible();
  await field.fill('Where?');
  await field.press('Enter');
  await expect(panel.getByRole('link', { name: 'First invoice' })).toBeVisible();
  expect(requests.at(-1)).toEqual({ q: 'Where?' });
});

test('a stopped or interrupted answer keeps its text and permits a new question', async ({ page }) => {
  await asUser(page, { ofServer: { ai_enabled: true, ai_chat_enabled: true } });
  await page.addInitScript(() => {
    const real = window.fetch;
    window.fetch = async (input, init) => {
      if (!String(input).endsWith('/api/documents/chat/')) return real(input, init);
      const current = JSON.parse(String(init?.body)).q;
      const body = new ReadableStream({
        start(control) {
          const send = (part: string) => control.enqueue(new TextEncoder().encode(part));
          send('The first part ');
          if (current === 'Stop here') {
            init?.signal?.addEventListener('abort', () => {
              control.close();
              document.documentElement.dataset.chat = 'stopped';
            });
          } else if (current === 'Interrupted') {
            setTimeout(() => control.error(new Error('interrupted')), 80);
          } else {
            setTimeout(() => send('and the last.\n\n__PAPERLESS_CHAT_'), 100);
            setTimeout(() => {
              send('METADATA__{"references":[{"id":7,"title":"April bill"}]}');
              control.close();
            }, 300);
          }
        },
      });
      return new Response(body, { headers: { 'Content-Type': 'text/event-stream' } });
    };
  });
  await page.goto('dashboard');
  await page.getByRole('button', { name }).click();
  const panel = page.getByRole('dialog', { name });
  const field = panel.getByRole('textbox');
  const ask = async (q: string) => {
    await field.fill(q);
    await field.press('Enter');
  };
  await ask('Stop here');
  await expect(panel.getByText('The first part', { exact: true })).toBeVisible();
  await panel.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(page.locator('html')).toHaveAttribute('data-chat', 'stopped');
  await expect(panel.getByText('Stopped', { exact: true })).toBeVisible();
  await ask('Interrupted');
  await expect(panel.getByRole('alert')).toBeVisible();
  await ask('Continue');
  await expect(panel.getByRole('link', { name: 'April bill' })).toBeVisible();
  await expect(panel.locator('li').filter({ hasText: 'The first part' })).toHaveCount(3);
  await expect(panel.getByText(/__PAPERLESS/)).toHaveCount(0);
  await expect(panel.getByRole('status').filter({ hasText: 'and the last.' })).toHaveCount(1);
});

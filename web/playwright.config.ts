import { defineConfig, devices } from '@playwright/test';

/** Another number lets two working copies run their tests at the same time. */
const port = Number(process.env.DEPAPER_E2E_PORT ?? 4321);

/**
 * The tests run against the built interface, below a path prefix and with the
 * content security policy of dev/server.ts.
 */
export default defineConfig({
  testDir: 'e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list'], ['html', { open: 'never' }]] : 'list',
  // Firefox needs some seconds for 10,000 rows on a busy machine.
  expect: { timeout: 15_000 },
  timeout: 60_000,
  use: {
    baseURL: `http://127.0.0.1:${port}/paperless/`,
    locale: 'en-US',
    timezoneId: 'Pacific/Auckland',
    trace: 'retain-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      testMatch:
        /(desktop|list|filters|document|entries|values|access|frame|preferences|settings|formats|selection|keys|server|upload|choices|preview|native-viewer|trash|labels|sections|languages|session|bulk|pages|saved-views|manage-views|delete-and-read|dates|custom-fields|sidebar|tasks|numbers)\.spec/,
      use: { ...devices['Desktop Chrome'] },
    },
    // The rules of docs/accessibility.md for each page and each dialog. CI has a job of its own for them.
    { name: 'accessibility', testMatch: /accessibility\.spec/, use: { ...devices['Desktop Chrome'] } },
    {
      name: 'firefox',
      testMatch:
        /(desktop|list|filters|document|entries|values|access|frame|preferences|settings|formats|selection|keys|server|upload|choices|preview|native-viewer|trash|labels|sections|bulk|pages|saved-views|manage-views|delete-and-read|dates|custom-fields|sidebar|tasks|numbers)\.spec/,
      use: { ...devices['Desktop Firefox'] },
    },
    {
      name: 'webkit',
      testMatch:
        /(desktop|list|filters|document|entries|values|access|frame|preferences|settings|formats|selection|keys|server|upload|choices|preview|native-viewer|trash|labels|sections|bulk|pages|saved-views|manage-views|delete-and-read|dates|custom-fields|sidebar|tasks|numbers)\.spec/,
      use: { ...devices['Desktop Safari'] },
    },
    {
      name: 'phone',
      testMatch: /phone\.spec/,
      use: { ...devices['iPhone 15'], viewport: { width: 390, height: 844 } },
    },
  ],
  webServer: {
    command: `pnpm exec vite build --mode test && node dev/server.ts --folder dist-test --port ${port} --prefix /paperless/`,
    url: `http://127.0.0.1:${port}/paperless/`,
    reuseExistingServer: false,
  },
});

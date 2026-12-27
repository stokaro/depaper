import { defineConfig, devices } from '@playwright/test';

/** Another number lets two working copies run their tests at the same time. */
const port = Number(process.env.DEPAPER_E2E_PORT ?? 4321);

/** A new file runs in all three browsers. These have their own project, or the same result in each browser. */
const inOneBrowser = /(accessibility|languages|phone|session)\.spec/;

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
      testIgnore: /(accessibility|phone)\.spec/,
      use: { ...devices['Desktop Chrome'] },
    },
    // The rules of docs/accessibility.md for each page and each dialog. CI has a job of its own for them.
    { name: 'accessibility', testMatch: /accessibility\.spec/, use: { ...devices['Desktop Chrome'] } },
    {
      name: 'firefox',
      testIgnore: inOneBrowser,
      use: { ...devices['Desktop Firefox'] },
    },
    {
      name: 'webkit',
      testIgnore: inOneBrowser,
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

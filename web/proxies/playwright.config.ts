import { defineConfig, devices } from '@playwright/test';

/** Browsers read cookies, report a lost connection and keep a script in a sandbox in their own ways. */
const inEachBrowser = /caddy|connection|accounts|scripts of a file/;

/**
 * The real server behind real proxies. `dev/proxies/test.sh` starts them. The
 * tests run one after the other, because they share one account and its limits.
 */
export default defineConfig({
  testDir: '.',
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: process.env.CI
    ? [['github'], ['list'], ['html', { open: 'never', outputFolder: '../playwright-report' }]]
    : 'list',
  outputDir: '../test-results',
  use: { ignoreHTTPSErrors: true, locale: 'en-US', trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    // One proxy is enough to see that other browsers read the cookies in the same way.
    { name: 'firefox', grep: inEachBrowser, use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', grep: inEachBrowser, use: { ...devices['Desktop Safari'] } },
  ],
});

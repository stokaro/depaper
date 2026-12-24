import { defineConfig, devices } from '@playwright/test';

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
    // One proxy is enough to see that other browsers read the cookies in the same way. How they
    // report a lost connection differs.
    { name: 'firefox', grep: /caddy|connection|accounts/, use: { ...devices['Desktop Firefox'] } },
    { name: 'webkit', grep: /caddy|connection|accounts/, use: { ...devices['Desktop Safari'] } },
  ],
});

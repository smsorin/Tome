import { defineConfig } from '@playwright/test'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// Visual regression tests. Run with `make visual` (builds the UI and the
// binary first). Update baselines deliberately: `make visual-update`.
const port = 4748
// Tests that write (e2e/edit.spec.ts) get their own server and graph copy, so
// they can't change what the read-only screenshot tests see.
export const EDIT_PORT = 4749
// e2e/devices.spec.ts approves devices on a server started with
// --approve-devices, so it needs to know where that server's graph is.
export const DEVICES_PORT = 4750
export const DEVICES_GRAPH = join(tmpdir(), `tracker-e2e-devices-${DEVICES_PORT}`)

const desktop = { viewport: { width: 1280, height: 800 } }
const mobile = { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 }

export default defineConfig({
  testDir: 'e2e',
  snapshotPathTemplate: '{testDir}/__screenshots__/{testFilePath}/{arg}-{projectName}{ext}',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: [['list'], ['html', { open: 'never', outputFolder: 'playwright-report' }]],
  outputDir: 'test-results',
  expect: {
    // Any colour change counts (threshold 0: Playwright's default 0.2 can't
    // see light-grey backgrounds, such as an editor left open). A handful of
    // pixels may differ: Chromium's anti-aliasing of rounded corners varies
    // between runs. Any real change touches far more pixels than that.
    toHaveScreenshot: { animations: 'disabled', caret: 'hide', threshold: 0, maxDiffPixels: 10 },
  },
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    browserName: 'chromium',
    locale: 'en-US',
    timezoneId: 'UTC',
    // Only e2e/offline.spec.ts runs the service worker; elsewhere it could
    // only add timing differences.
    serviceWorkers: 'block',
  },
  projects: [
    { name: 'desktop-light', use: { ...desktop, colorScheme: 'light' } },
    { name: 'desktop-dark', use: { ...desktop, colorScheme: 'dark' } },
    { name: 'mobile-light', use: { ...mobile, colorScheme: 'light' } },
    { name: 'mobile-dark', use: { ...mobile, colorScheme: 'dark' } },
  ],
  webServer: [
    { port },
    { port: EDIT_PORT },
    { port: DEVICES_PORT, env: { TRACKER_E2E_GRAPH: DEVICES_GRAPH, TRACKER_E2E_ARGS: '--approve-devices' } },
  ].map(({ port: p, env }) => ({
    command: 'node e2e/serve.mjs',
    url: `http://127.0.0.1:${p}/api/health`,
    env: { TRACKER_E2E_PORT: String(p), ...env },
    reuseExistingServer: false,
    timeout: 30_000,
  })),
})

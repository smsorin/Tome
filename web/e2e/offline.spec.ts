import type { Page } from '@playwright/test'
import { EDIT_PORT } from '../playwright.config.ts'
import { expect, test } from './fixtures.ts'

test.use({ serviceWorkers: 'allow' })

test('installable: manifest and icons', async ({ page }) => {
  await page.goto('/')
  const href = await page.locator('link[rel="manifest"]').getAttribute('href')
  const manifest = await (await page.request.get(href!)).json()
  expect(manifest).toMatchObject({ name: 'Tracker', start_url: '/', display: 'standalone' })
  for (const icon of manifest.icons) {
    const resp = await page.request.get(icon.src)
    expect(resp.headers()['content-type']).toBe('image/png')
  }
})

test('offline: opens, shows saved copies, and says what is missing', async ({ page, context, isMobile }) => {
  // Online: view a page. The app also keeps the last 14 days' journals.
  await page.goto('/page/Project%20Alpha')
  await expect(page.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeVisible()
  await page.evaluate(() => navigator.serviceWorker.ready)
  await page.waitForLoadState('networkidle')

  // Offline: the app still opens, from the service worker, with the copy.
  await context.setOffline(true)
  await page.reload()
  await expect(page.getByRole('status')).toContainText('Offline: showing the copies saved on this device')
  await expect(page.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeVisible()
  await expect(page).toHaveScreenshot('offline-page.png', { fullPage: true })

  // A recent journal that was never opened here.
  if (isMobile) await page.getByRole('button', { name: 'Menu' }).click()
  await page.getByRole('region', { name: 'Journals' }).getByRole('link', { name: '2026/12/11' }).click()
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/11' })).toBeVisible()
  await expect(page.getByText('Office party: bring the cake')).toBeVisible()

  // A page that was never fetched.
  await page.goto('/page/Tax%20return')
  await expect(page.getByText("Offline: this isn't saved on this device yet. It loads once you're back online.")).toBeVisible()
  await expect(page.locator('main')).toHaveScreenshot('offline-missing.png')

  // Back online: the notice goes away and the page loads.
  await context.setOffline(false)
  await expect(page.getByRole('status')).toHaveCount(0)
  await page.reload()
  await expect(page.getByRole('heading', { level: 1, name: 'Tax return' })).toBeVisible()
})

// Writing offline: against the edit server (see playwright.config.ts), each
// project on a page (or journal day) of its own.
test.describe('offline edits', () => {
  test.use({ baseURL: `http://127.0.0.1:${EDIT_PORT}` })
  const PROJECTS = ['desktop-light', 'desktop-dark', 'mobile-light', 'mobile-dark']
  const api = (title: string) => `/api/pages/${encodeURIComponent(title)}`
  const serverContent = async (page: Page, title: string) => (await (await page.request.get(api(title))).json()).content

  test('are kept on the device and sync when back online', async ({ page, context }, info) => {
    const title = `Offline edit (${info.project.name})`
    const base = (await (await page.request.get(api(title))).json()).version
    await page.request.put(api(title), { data: { content: '- Written online\n', base_version: base } })
    await page.goto(`/page/${encodeURIComponent(title)}`)
    await page.evaluate(() => navigator.serviceWorker.ready)
    await page.waitForLoadState('networkidle')

    await context.setOffline(true)
    await page.locator('.block-body').filter({ hasText: 'Written online' }).click()
    await page.keyboard.press('End')
    await page.keyboard.press('Enter')
    await page.keyboard.type('Written offline')
    await page.keyboard.press('Escape')
    await expect(page.locator('.save-status')).toHaveText('Saved on this device')
    await expect(page.locator('.offline-bar')).toContainText('1 page is waiting to sync.')
    await expect(page.locator('main')).toHaveScreenshot('offline-queued.png')

    // Still there after a reload, offline.
    await page.reload()
    await expect(page.locator('.block-body').filter({ hasText: 'Written offline' })).toBeVisible()
    // Leave the page: the background sync sends it.
    await page.goto('/')
    await context.setOffline(false)
    await expect.poll(() => serverContent(page, title)).toBe('- Written online\n- Written offline\n')
    await expect(page.locator('.offline-bar')).toHaveCount(0)
  })

  test('are sent by the service worker when the browser wakes it, with the app closed', async ({ page, context, baseURL }, info) => {
    const title = `Background sync (${info.project.name})`
    await page.goto(`/page/${encodeURIComponent(title)}`)
    await page.evaluate(() => navigator.serviceWorker.ready)
    await page.waitForLoadState('networkidle')
    await context.setOffline(true)
    await page.getByText('Click to start writing').click()
    await page.keyboard.type('Written on the train')
    await page.keyboard.press('Escape')
    await expect(page.locator('.save-status')).toHaveText('Saved on this device')

    // Close the app; the browser then wakes the worker, as Chrome does on Android.
    const cdp = await context.newCDPSession(page)
    const registration = new Promise<string>((resolve) =>
      cdp.on('ServiceWorker.workerRegistrationUpdated', ({ registrations }) => {
        const ours = registrations.find((r) => r.scopeURL.startsWith(baseURL!))
        if (ours) resolve(ours.registrationId)
      }),
    )
    await cdp.send('ServiceWorker.enable')
    const registrationId = await registration
    await page.goto('about:blank')
    await context.setOffline(false)
    const url = `${baseURL}${api(title)}`
    const onServer = async () => (await (await context.request.get(url)).json()).content
    expect(await onServer()).toBe('')
    await cdp.send('ServiceWorker.dispatchSyncEvent', { origin: baseURL!, registrationId, tag: 'tracker-outbox', lastChance: false })
    await expect.poll(onServer).toBe('- Written on the train\n')

    // Opened again, there's nothing left to send, and the edit is there.
    await page.goto(`/page/${encodeURIComponent(title)}`)
    await expect(page.locator('.block-body').filter({ hasText: 'Written on the train' })).toBeVisible()
    await expect(page.locator('.save-status')).toHaveCount(0)
  })

  test("today's journal can be started offline", async ({ page, context }, info) => {
    // A day of its own per project, with no journal yet.
    const day = 25 + PROJECTS.indexOf(info.project.name)
    await page.clock.setFixedTime(new Date(`2026-12-${day}T10:00:00Z`))
    await page.goto('/')
    await page.evaluate(() => navigator.serviceWorker.ready)
    await page.waitForLoadState('networkidle')

    await context.setOffline(true)
    await page.locator('.topbar .today, .sidebar .today').locator('visible=true').click()
    await expect(page.getByRole('heading', { level: 1, name: `2026/12/${day}` })).toBeVisible()
    await page.keyboard.type('Started offline')
    await page.keyboard.press('Escape')
    await expect(page.locator('.save-status')).toHaveText('Saved on this device')
    await expect(page.locator('main')).toHaveScreenshot('offline-today.png')

    // The server runs on the real date, and Today follows the server's: have it agree with the test's.
    await page.route('**/api/journals/today', async (route) =>
      route.fulfill({ response: await page.request.get(api(`2026/12/${day}`)) }),
    )
    await context.setOffline(false)
    await expect.poll(() => serverContent(page, `2026/12/${day}`)).toBe('- Started offline\n')
    await expect(page.locator('.save-status')).toHaveText('Saved')
    await page.unrouteAll({ behavior: 'ignoreErrors' }) // one may still be on its way
  })
})

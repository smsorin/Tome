import { expect, test } from './fixtures.ts'

test.use({ serviceWorkers: 'allow' })

test('installable: manifest and icons', async ({ page }) => {
  await page.goto('/')
  const href = await page.locator('link[rel="manifest"]').getAttribute('href')
  const manifest = await (await page.request.get(href!)).json()
  expect(manifest).toMatchObject({ name: 'Tracker', start_url: '/today', display: 'standalone' })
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

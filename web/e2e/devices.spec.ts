import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import { DEVICES_GRAPH, DEVICES_PORT } from '../playwright.config.ts'
import { expect, test } from './fixtures.ts'

// Device approval (D-034). The screenshot uses a fixed answer, since real
// codes are random; the flow below runs against a server started with
// --approve-devices.

test('a device that is not approved sees only "Access denied"', async ({ page }) => {
  await page.route('/api/**', (route) =>
    route.request().url().endsWith('/api/health')
      ? route.continue()
      : route.fulfill({ status: 403, json: { error: 'device not allowed', code: 'K7QM3P' } }),
  )
  await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Access denied' })).toBeVisible()
  await expect(page).toHaveScreenshot('denied.png', { fullPage: true })
})

const tome = resolve(import.meta.dirname, '../../target/debug/tome')

test.describe('approval', () => {
  test.use({ baseURL: `http://127.0.0.1:${DEVICES_PORT}` })

  test('approving the code on the server lets the device in after a reload', async ({ page }, info) => {
    await page.goto('/')
    const code = (await page.locator('.device-code').textContent())!
    expect(code).toMatch(/^[A-Z2-9]{6}$/)
    const listed = execFileSync(tome, ['devices', '--dir', DEVICES_GRAPH], { encoding: 'utf8' })
    expect(listed).toContain(code)

    // Every project's browser is a separate device, approved under its own name.
    execFileSync(tome, ['devices', 'allow', code, '--name', info.project.name, '--dir', DEVICES_GRAPH])
    await page.reload()
    await expect(page.getByRole('heading', { level: 1, name: '2026/12/24' })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'Access denied' })).toHaveCount(0)

    // Opened from another site, it stays approved. There's no service worker
    // here, so the page itself comes from the server.
    await page.route('http://elsewhere.test/', (route) =>
      route.fulfill({ contentType: 'text/html', body: `<a href="http://127.0.0.1:${DEVICES_PORT}/">Tome</a>` }),
    )
    await page.goto('http://elsewhere.test/')
    await page.getByRole('link', { name: 'Tome' }).click()
    await expect(page.getByRole('heading', { level: 1, name: '2026/12/24' })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'Access denied' })).toHaveCount(0)

    execFileSync(tome, ['devices', 'revoke', info.project.name, '--dir', DEVICES_GRAPH])
    await page.reload()
    await expect(page.getByRole('heading', { name: 'Access denied' })).toBeVisible()
  })
})

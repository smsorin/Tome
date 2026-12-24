import { expect, test } from './fixtures.ts'

test('app shell with page list', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('5 pages loaded.')).toBeVisible()
  await page.evaluate(() => document.fonts.ready)
  await expect(page).toHaveScreenshot('shell.png', { fullPage: true })
})

import { expect, test } from './fixtures.ts'

test('home: sidebar and hint', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByText('Pick a page')).toBeVisible()
  await expect(page).toHaveScreenshot('home.png', { fullPage: true })
})

test('mobile menu opens and navigates', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'the menu only exists on small screens')
  await page.goto('/')
  await page.getByRole('button', { name: 'Menu' }).click()
  await expect(page.getByRole('link', { name: 'Project Alpha' })).toBeVisible()
  await expect(page).toHaveScreenshot('menu-open.png', { fullPage: true })

  await page.getByRole('link', { name: 'Project Alpha' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Books/Fiction' }).first()).not.toBeInViewport()
})

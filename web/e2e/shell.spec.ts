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

test('the calendar moves between months and opens journals', async ({ page, isMobile }) => {
  await page.goto('/')
  if (isMobile) await page.getByRole('button', { name: 'Menu' }).click()
  const calendar = page.getByRole('region', { name: 'Journals' })
  await expect(calendar).toContainText('December 2026')
  await calendar.getByRole('button', { name: 'Previous month' }).click()
  await expect(calendar).toContainText('November 2026')
  await expect(calendar.getByRole('link')).toHaveCount(0)
  await expect(calendar).toHaveScreenshot('calendar-november.png')
  await calendar.getByRole('button', { name: 'Next month' }).click()
  await calendar.getByRole('link', { name: '2026/12/11' }).click()
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/11' })).toBeVisible()
})

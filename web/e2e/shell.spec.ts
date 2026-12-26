import { expect, test } from './fixtures.ts'

test("home: today's journal, without a cursor", async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/24' })).toBeVisible()
  await expect(page.getByRole('textbox')).toHaveCount(0)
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

test('pages sort by recent edits and journal mentions, or by name', async ({ page, isMobile }) => {
  await page.goto('/')
  const nav = page.getByRole('navigation')
  if (isMobile) await page.getByRole('button', { name: 'Menu' }).click()
  else {
    // Closed at first, and then as it was left.
    await expect(nav.getByRole('listitem')).toHaveCount(0)
    await nav.getByRole('button', { name: 'Pages' }).click()
    await expect(nav.getByRole('button', { name: 'Recent' })).toBeVisible()
    await page.reload()
  }
  const names = nav.getByRole('listitem')
  // Mentioned in the 24th's journal, then the latest edits, then the rest by name.
  await expect(names).toHaveText([
    'Books/Fiction',
    'Project Alpha',
    'Fix bike',
    'Write report',
    'Build a treehouse',
    'Paint the fence',
    'Plan trip',
    'Q&A',
    'Renew passport',
    'Tax return',
  ])
  await expect(nav).toHaveScreenshot('pages-recent.png')
  await nav.getByRole('button', { name: 'Recent' }).click()
  await expect(names).toHaveText([
    'Books/Fiction',
    'Build a treehouse',
    'Fix bike',
    'Paint the fence',
    'Plan trip',
    'Project Alpha',
    'Q&A',
    'Renew passport',
    'Tax return',
    'Write report',
  ])
  await expect(nav).toHaveScreenshot('pages-by-name.png')
})

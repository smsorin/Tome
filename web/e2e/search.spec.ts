import { expect, test } from './fixtures.ts'

// Read-only, on the fixture graph.
test('search finds text in the notes', async ({ page, isMobile }) => {
  // The server's own answer, but sorted: grep's order within a directory
  // depends on the file system.
  await page.route('**/api/search?*', async (route) => {
    const response = await route.fetch()
    const json = (await response.json()) as { pages: { title: string }[] }
    json.pages.sort((a, b) => a.title.localeCompare(b.title, 'en'))
    await route.fulfill({ response, json })
  })
  await page.goto('/')
  await page.locator(isMobile ? '.topbar' : '.sidebar').getByRole('link', { name: 'Search' }).click()
  const box = page.getByRole('searchbox')
  await expect(box).toBeFocused()
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('search-empty.png', { fullPage: true })

  await page.keyboard.type('book')
  const hits = page.locator('.search-hit')
  await expect(hits).toHaveCount(3)
  await expect(page).toHaveURL(/\/search\?q=book$/)
  await expect(page).toHaveScreenshot('search-results.png', { fullPage: true })

  await hits.first().click()
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/20' })).toBeVisible()
  await page.goBack()
  await expect(box).toHaveValue('book')
  await expect(hits).toHaveCount(3)

  await page.locator('.icon-button[aria-label="Privacy"]:visible').click()
  await expect(page.locator('.search-hit [data-veiled]')).toHaveCount(3)
  await expect(page).toHaveScreenshot('search-privacy.png', { fullPage: true })
  await box.fill('no such text')
  await expect(page.getByText('Nothing found for “no such text”.')).toBeVisible()
})

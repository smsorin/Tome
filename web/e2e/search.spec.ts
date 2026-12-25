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

test('search by meaning and with an answer', async ({ page }) => {
  // The providers are replaced here; crates/tracker/tests/{related,ask}.rs test the server.
  await page.route('**/api/ai', (route) => route.fulfill({ json: { assistant: true, embeddings: true } }))
  await page.route('**/api/similar?*', (route) =>
    route.fulfill({
      json: [
        { title: '2026/12/20', text: 'Found a good price for the train to Lisbon' },
        { title: 'Plan trip', text: 'Plan trip' },
        { title: 'Renew passport', text: 'Needed before we travel in spring' },
      ],
    }),
  )
  let finish = () => {}
  const thinking = new Promise<void>((resolve) => (finish = resolve))
  await page.route('**/api/ask', async (route) => {
    await thinking
    const text =
      'Two things are still open:\n\n- **Passport:** renew it first, see [[Renew passport]].\n- **Hotel:** not booked yet, see [[Plan trip]].\n\nThe train was looked up on [[2026/12/20]].'
    await route.fulfill({ json: { text, truncated: false, model: 'claude-opus-5-6' } })
  })
  await page.goto('/search')
  const button = page.getByRole('button', { name: 'Ask AI' })
  await expect(button).toBeDisabled()
  await page.getByRole('searchbox').fill('What is left to do before the holiday?')
  await expect(page.locator('.similar .search-hit')).toHaveCount(3)
  await expect(page.getByText('Nothing found for')).toBeVisible()
  await page.keyboard.press('Enter')
  await expect(page.getByText('Reading all your notes')).toBeVisible()
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('search-ai-waiting.png', { fullPage: true })

  finish()
  await expect(page.locator('.answer-text')).toBeVisible()
  await expect(page).toHaveScreenshot('search-ai-answer.png', { fullPage: true })

  // Still there when coming back from a page it names.
  await page.locator('.answer-text').getByRole('link', { name: 'Renew passport' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Renew passport' })).toBeVisible()
  await page.goBack()
  await expect(page.locator('.answer-text')).toBeVisible()

  await page.locator('.icon-button[aria-label="Privacy"]:visible').click()
  await expect(page.locator('.similar [data-veiled]')).toHaveCount(2)
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('search-ai-privacy.png', { fullPage: true })
})

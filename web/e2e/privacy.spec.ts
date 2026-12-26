import { expect, test } from './fixtures.ts'

// Read-only: nothing here changes the fixture graph.
test('privacy mode blurs all but the current root', async ({ page }) => {
  await page.goto('/page/Project%20Alpha')
  const privacy = page.getByRole('button', { name: 'Privacy' })
  await privacy.click()
  await expect(privacy).toHaveAttribute('aria-pressed', 'true')
  // Drawn anew, all at once: when Chromium only redraws the button, its rounded
  // corners can come out a shade different.
  await page.reload()
  await expect(page.locator('.blocks.root > .block').first()).toBeVisible()
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('privacy-all-blurred.png', { fullPage: true })

  // Pressing a nested point shows its root, without editing it.
  const child = page.locator('.block-body').filter({ hasText: 'Ship the thing' })
  await child.click()
  await expect(page.getByRole('textbox')).toHaveCount(0)
  await expect(page.locator('.blocks.root > .block:not([data-veiled])')).toHaveCount(1)
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('privacy-one-root.png', { fullPage: true })

  // The next press edits. Pressing something else blurs this root again.
  await child.click()
  await expect(page.getByRole('textbox', { name: 'Edit block' })).toBeFocused()
  await page.locator('.backlink').first().click()
  await expect(page.locator('.blocks.root > .block:not([data-veiled])')).toHaveCount(0)
  await expect(page.locator('.backlink:not([data-veiled])')).toHaveCount(1)

  // Still on after a reload, with everything blurred.
  await page.reload()
  await expect(page.locator('.blocks.root > .block').first()).toBeVisible()
  await expect(page.locator('.block:not([data-veiled] .block, [data-veiled])')).toHaveCount(0)
})

test('switching privacy mode on keeps the cursor and the root being edited', async ({ page }) => {
  await page.goto('/page/Project%20Alpha')
  await page.locator('.block-body').filter({ hasText: 'Ship the thing' }).click()
  const editor = page.getByRole('textbox', { name: 'Edit block' })
  await expect(editor).toBeFocused()
  await page.getByRole('button', { name: 'Privacy' }).click()
  await expect(editor).toBeFocused()
  await expect(page.locator('.blocks.root > .block:not([data-veiled])')).toHaveCount(1)
})

test('the privacy button stays in view when scrolling', async ({ page }) => {
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 200 })
  await page.goto('/page/Project%20Alpha')
  await expect(page.locator('.backlink').last()).toBeVisible()
  await page.evaluate(() => {
    window.scrollTo(0, document.body.scrollHeight)
    document.querySelector('.sidebar')!.scrollTop = 1000
  })
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0)
  await expect(page.getByRole('button', { name: 'Privacy' })).toBeInViewport({ ratio: 1 })
})

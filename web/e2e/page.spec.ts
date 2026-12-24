import { expect, test } from './fixtures.ts'

// Each page from the fixture graph, as it renders. See tests/fixtures/graph/.
const pages = [
  { name: 'project-alpha', path: '/page/Project%20Alpha', title: 'Project Alpha' },
  { name: 'journal', path: '/page/2026%2F12%2F20', title: '2026/12/20' },
  { name: 'journal-today', path: '/page/2026%2F12%2F24', title: '2026/12/24' },
  // color:: #D97706 tints its header (and its day in the calendar).
  { name: 'journal-colored', path: '/page/2026%2F12%2F11', title: '2026/12/11' },
  { name: 'namespaced-with-backlinks', path: '/page/Books%2FFiction', title: 'Books/Fiction' },
  { name: 'missing-page', path: '/page/Deep%20Work', title: 'Deep Work' },
  { name: 'non-outline', path: '/page/Q%26A', title: 'Q&A' },
]

for (const p of pages) {
  test(`page: ${p.name}`, async ({ page }) => {
    await page.goto(p.path)
    await expect(page.getByRole('heading', { level: 1, name: p.title })).toBeVisible()
    await expect(page).toHaveScreenshot(`${p.name}.png`, { fullPage: true })
  })
}

test('raw view', async ({ page }) => {
  await page.goto('/page/Project%20Alpha')
  await page.getByRole('button', { name: 'Raw' }).click()
  await expect(page.getByRole('textbox', { name: 'Edit page' })).toContainText('alias:: Alpha')
  await expect(page).toHaveScreenshot('raw-view.png', { fullPage: true })
})

test('links, aliases and backlinks navigate', async ({ page }) => {
  await page.goto('/page/2026%2F12%2F24')
  // [[Alpha]] is an alias: it opens Project Alpha.
  await page.getByRole('link', { name: 'Alpha', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeVisible()
  await expect(page).toHaveURL(/\/page\/Alpha$/)

  // Backlink group titles lead back to the referencing journal.
  await page.locator('.backlinks').getByRole('link', { name: '2026/12/20' }).click()
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/20' })).toBeVisible()

  // Browser back returns to the previous page.
  await page.goBack()
  await expect(page.getByRole('heading', { level: 1, name: 'Project Alpha' })).toBeVisible()
})

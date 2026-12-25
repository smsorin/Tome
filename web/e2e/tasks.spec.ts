import { expect, test } from './fixtures.ts'

// Task fixtures (tests/fixtures/graph), with the server's "today" pinned to
// 2026-12-24: Renew passport (overdue), Fix bike (no next step, bad deadline),
// Tax return (no deadline), Write report (due today), Plan trip (in 17 days),
// Paint the fence (blocked), Build a treehouse (a spark), and done/Buy gifts.

test('tasks page', async ({ page }) => {
  await page.goto('/tasks')
  await expect(page.getByRole('heading', { name: /Needs attention/ })).toBeVisible()
  await expect(page.locator('.task-item')).toHaveCount(7)
  await expect(page).toHaveScreenshot('tasks.png', { fullPage: true })
})

const banners = [
  { name: 'task-overdue', path: '/page/Renew%20passport', state: 'Needs attention' },
  { name: 'task-waiting', path: '/page/Plan%20trip', state: 'Waiting' },
  { name: 'task-blocked', path: '/page/Paint%20the%20fence', state: 'Blocked' },
  { name: 'spark', path: '/page/Build%20a%20treehouse', state: 'Idea', region: 'Spark' },
  { name: 'task-done', path: '/page/Buy%20gifts', state: 'Done' },
]

for (const b of banners) {
  test(`banner: ${b.name}`, async ({ page }) => {
    await page.goto(b.path)
    await expect(page.getByRole('region', { name: b.region ?? 'Task' })).toContainText(b.state)
    await expect(page).toHaveScreenshot(`${b.name}.png`, { fullPage: true })
  })
}

test('a link to a done task opens it', async ({ page }) => {
  await page.goto('/page/2026%2F12%2F20')
  await page.getByRole('link', { name: 'Buy gifts' }).click()
  await expect(page.getByRole('region', { name: 'Task' })).toContainText('Done')
})

import { expect, test } from './fixtures.ts'

// The server's part is tested in crates/tracker/tests/settings.rs. Here the
// answers that depend on the time, the machine or its keys are replaced.
const NOW = Date.parse('2026-12-24T10:00:00Z') / 1000
const providers = [
  {
    name: 'claude',
    default_model: 'claude-opus-5-6',
    default_quick_model: 'claude-haiku-5-5',
    default_embedding_model: null,
    key_variable: 'ANTHROPIC_API_KEY',
    has_key: false,
  },
  {
    name: 'gemini',
    default_model: 'gemini-helium',
    default_quick_model: 'gemini-3.5-flash-lite',
    default_embedding_model: 'gemini-embedding-2',
    key_variable: 'GEMINI_API_KEY',
    has_key: true,
  },
]
const text = '# My settings\n[ai.embeddings]\nprovider = "gemini"\nmin_similarity = 0.62\n'
const form = {
  assistant: { on: false, provider: 'claude', model: null },
  embeddings: { on: true, provider: 'gemini', model: null },
  min_similarity: 0.62,
  fragments: true,
  ranking: { on: false, provider: 'claude', model: null },
  spelling: true,
  words: ['homelab', 'traefik'],
}
const lines = [
  ['INFO', 'opened graph root=/notes pages=1204'],
  ['INFO', 'listening on http://0.0.0.0:4747'],
  ['INFO', 'saved path="pages/Plan trip.md" merged=false conflict=false'],
  ['WARN', 'embedding notes failed, next try in 60s: rate limit reached: quota exceeded for this minute'],
  ['ERROR', 'committing failed, trying again later: jj commit: the working copy is stale'],
]

test('settings, status and log', async ({ page, isMobile }) => {
  await page.route('**/api/settings', (route) => {
    if (route.request().method() === 'GET') return route.fulfill({ json: { text, form, error: null, providers } })
    return route.fulfill({ status: 400, json: { error: 'line 2: unknown field `embedings`' } })
  })
  await page.route('**/api/status', (route) =>
    route.fulfill({
      json: {
        embeddings: {
          model: 'gemini-embedding-2',
          state: 'waiting',
          done: 5300,
          total: 12480,
          error: 'rate limit reached: quota exceeded for this minute',
          next_try: NOW + 60,
        },
        commits: { last: NOW - 3 * 3600, waiting: 2, due: NOW + 480, error: null },
      },
    }),
  )
  await page.route('**/api/logs?*', (route) =>
    route.fulfill({
      json: route.request().url().endsWith('after=0')
        ? lines.map(([level, text], i) => ({ id: i + 1, time: NOW - 600 + 60 * i, level, text }))
        : [],
    }),
  )
  await page.route('**/api/empty-bullets', (route) => route.fulfill({ json: { bullets: 214, pages: 31 } }))
  await page.goto('/')
  await page.locator(isMobile ? '.topbar' : '.sidebar').getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByText('5,300 of 12,480 sentences')).toBeVisible()
  await expect(page.locator('.log div')).toHaveCount(lines.length)
  await page.mouse.move(0, 0)
  await expect(page).toHaveScreenshot('settings.png', { fullPage: true })

  await page.getByRole('checkbox', { name: 'Ask AI' }).check()
  await expect(page.getByText("ANTHROPIC_API_KEY isn't set")).toBeVisible()
  await expect(page.locator('.settings section').first()).toHaveScreenshot('settings-changed.png')
  await page.getByRole('button', { name: 'Undo' }).click()

  await page.getByRole('button', { name: 'Look for them' }).click()
  await expect(page.getByText('Found 214 empty bullets on 31 pages.')).toBeVisible()
  await page.getByRole('button', { name: 'Raw' }).click()
  await page.getByRole('textbox', { name: '.tracker' }).fill(text.replace('embeddings', 'embedings'))
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('alert')).toBeVisible()
  await page.mouse.move(0, 0)
  await page.evaluate(() => (document.activeElement as HTMLElement).blur())
  await expect(page).toHaveScreenshot('settings-raw.png', { fullPage: true })
})

test('settings of the real server', async ({ page }) => {
  // Read-only here, as all projects share this server: the form comes from it.
  await page.goto('/settings')
  await expect(page.getByRole('checkbox', { name: 'Find by meaning' })).not.toBeChecked()
  await expect(page.getByText('None yet')).toBeVisible()
  await expect(page.getByRole('log')).toContainText('listening on http://')
})

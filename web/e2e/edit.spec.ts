import type { APIRequestContext, Page, TestInfo } from '@playwright/test'
import { EDIT_PORT } from '../playwright.config.ts'
import { FROZEN_NOW, expect, test } from './fixtures.ts'

// Editing writes to the graph, so these tests run against their own server
// (see playwright.config.ts). All four projects run them at once against
// that server: each test works on a page of its own, named after the
// project, and screenshots show only the page, not the sidebar (which lists
// the other projects' pages too).
test.use({ baseURL: `http://127.0.0.1:${EDIT_PORT}` })

const pageName = (info: TestInfo, name: string) => `${name} (${info.project.name})`
const url = (title: string) => `/page/${encodeURIComponent(title)}`
const api = (title: string) => `/api/pages/${encodeURIComponent(title)}`

/** Writes a page through the API, as another device would. */
async function put(request: APIRequestContext, title: string, content: string, base?: string) {
  const version = base ?? (await (await request.get(api(title))).json()).version
  const resp = await request.put(api(title), { data: { content, base_version: version } })
  expect(resp.ok()).toBe(true)
  return resp.json()
}

const block = (page: Page, text: string) => page.locator('.block-body').filter({ hasText: text })
const editor = (page: Page) => page.getByRole('textbox', { name: 'Edit block' })
const shot = (page: Page, name: string) => expect(page.locator('main')).toHaveScreenshot(name)

test('edit blocks inline with outline keys', async ({ page }, info) => {
  const title = pageName(info, 'Edit outline')
  await put(page.request, title, '- First block with a [[link]]\n- Second block\n\t- A child\n')
  await page.goto(url(title))

  await block(page, 'First block').click()
  await expect(editor(page)).toHaveText('First block with a [[link]]')
  await shot(page, 'edit-block.png')

  await page.keyboard.press('End')
  await page.keyboard.type(' and more')
  await page.keyboard.press('Enter')
  await page.keyboard.type('New block, indented')
  await page.keyboard.press('Tab')
  // Autosave runs while editing; wait for it so the status is stable.
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-new-indented-block.png')

  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-saved.png')
  const saved = await (await page.request.get(api(title))).json()
  expect(saved.content).toBe(
    '- First block with a [[link]] and more\n\t- New block, indented\n- Second block\n\t- A child\n',
  )
})

test('autocomplete page names', async ({ page }, info) => {
  const title = pageName(info, 'Edit autocomplete')
  await put(page.request, title, '- Links: \n')
  await page.goto(url(title))
  await block(page, 'Links').click()
  await page.keyboard.press('End')
  await page.keyboard.type('[[proj')
  await expect(page.getByRole('option', { name: 'Project Alpha' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-autocomplete.png')
  // CodeMirror accepts a completion only once it has been open for a moment
  // (by Date.now()), and the clock is frozen: move it on.
  await page.clock.setFixedTime(FROZEN_NOW.getTime() + 1000)
  await page.keyboard.press('Enter')
  await expect(editor(page)).toHaveText('Links: [[Project Alpha]]')
})

test('create a page by writing in it', async ({ page }, info) => {
  const title = pageName(info, 'Brand new page')
  await page.goto(url(title))
  await page.getByRole('button', { name: /doesn't exist yet/ }).click()
  await page.keyboard.type('Hello from a new page')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  if (info.project.use.isMobile) await page.getByRole('button', { name: 'Menu' }).click()
  await expect(page.getByRole('navigation').getByRole('link', { name: title })).toBeVisible()
  const saved = await (await page.request.get(api(title))).json()
  expect(saved.path).toBe(`pages/${title}.md`)
})

test('edits made elsewhere meanwhile are merged', async ({ page }, info) => {
  const title = pageName(info, 'Edit merge')
  await put(page.request, title, '- Mine to edit\n- Untouched\n- Theirs to edit\n')
  await page.goto(url(title))
  await expect(block(page, 'Mine to edit')).toBeVisible()
  // Another device changes the second block after this page was loaded.
  await put(page.request, title, '- Mine to edit\n- Untouched\n- Theirs to edit, changed elsewhere\n')

  await block(page, 'Mine to edit').click()
  await page.keyboard.press('End')
  await page.keyboard.type(', changed here')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved (merged with changes made elsewhere)')
  await expect(block(page, 'changed elsewhere')).toBeVisible()
  await shot(page, 'edit-merged.png')
})

test('conflicting edits are shown with a banner', async ({ page }, info) => {
  const title = pageName(info, 'Edit conflict')
  const { version } = await put(page.request, title, '- Original\n')
  await put(page.request, title, '- Changed on the phone\n', version)
  await put(page.request, title, '- Changed on the laptop\n', version)
  await page.goto(url(title))
  await expect(page.getByRole('region', { name: 'Conflict' })).toBeVisible()
  await shot(page, 'edit-conflict.png')
})

test("Today opens today's journal ready to type", async ({ page, isMobile }) => {
  await page.goto('/')
  await page.locator(isMobile ? '.topbar' : '.sidebar').getByRole('link', { name: 'Today' }).click()
  await expect(page).toHaveURL(/\/today$/)
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/24' })).toBeVisible()
  await expect(editor(page)).toBeFocused()
  await shot(page, 'today.png')
})

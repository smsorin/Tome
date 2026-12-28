import type { APIRequestContext, Locator, Page, TestInfo } from '@playwright/test'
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

test('switch a task to in progress, done, and back', async ({ page }, info) => {
  const title = pageName(info, 'Edit markers')
  const content = '- LATER read a [[link]]\n- TODO write\n\t- DONE outline\n'
  await put(page.request, title, content)
  await page.goto(url(title))
  const saved = async () => (await (await page.request.get(api(title))).json()).content

  await page.getByRole('button', { name: 'LATER' }).click()
  await page.getByRole('button', { name: 'TODO' }).click()
  await expect(editor(page)).toBeHidden()
  await expect.poll(saved).toBe('- NOW read a [[link]]\n- DOING write\n\t- DONE outline\n')
  await expect(page.getByRole('status')).toHaveText('Saved')
  // Off the label, so its hover style isn't in the screenshot.
  await page.mouse.move(0, 0)
  await shot(page, 'edit-markers-switched.png')

  await page.getByRole('button', { name: 'NOW' }).click()
  await page.getByRole('button', { name: 'DOING' }).click()
  await expect.poll(saved).toBe('- DONE read a [[link]]\n- DONE write\n\t- DONE outline\n')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await page.mouse.move(0, 0)
  await shot(page, 'edit-markers-done.png')

  await page.getByRole('button', { name: 'DONE' }).nth(0).click()
  await page.getByRole('button', { name: 'DONE' }).nth(0).click()
  await expect.poll(saved).toBe(content)
})

/** Which row of the open editor, as shown, the cursor is in (from 0), and how many there are. */
const cursorRow = (page: Page) =>
  editor(page).evaluate((el) => {
    const height = parseFloat(getComputedStyle(el).lineHeight)
    const caret = document.getSelection()!.getRangeAt(0).getBoundingClientRect()
    const box = el.getBoundingClientRect()
    return { row: Math.floor((caret.y + caret.height / 2 - box.y) / height), rows: Math.round(box.height / height) }
  })

test('up and down move by the lines shown, page up and down by blocks', async ({ page }, info) => {
  const title = pageName(info, 'Edit moving')
  const long = 'Some words that go on for long enough to need several rows. '.repeat(5).trim()
  // Bug 003: the first line of the block is shown as several rows.
  await put(page.request, title, `- Above\n- ${long}\n  Second line\n- Below\n`)
  await page.goto(url(title))
  await block(page, 'Above').click()
  await page.keyboard.press('ArrowDown')
  await expect(editor(page)).toContainText('Some words')
  for (let i = 0; i < 5; i++) await page.keyboard.press('ArrowRight')
  const { row, rows } = await cursorRow(page)
  expect(row).toBe(0)
  expect(rows).toBeGreaterThan(2)

  // Down and back up, in the same block.
  await page.keyboard.press('ArrowDown')
  expect((await cursorRow(page)).row).toBe(1)
  await page.keyboard.press('ArrowUp')
  await expect(editor(page)).toContainText('Some words')
  expect((await cursorRow(page)).row).toBe(0)

  // Through all rows, and only then to the next block.
  for (let i = 1; i < rows; i++) {
    await page.keyboard.press('ArrowDown')
    expect((await cursorRow(page)).row).toBe(i)
  }
  await page.keyboard.press('ArrowDown')
  await expect(editor(page)).toHaveText('Below')
  await page.keyboard.press('ArrowUp')
  await expect(editor(page)).toContainText('Some words')
  for (let i = rows - 2; i >= 0; i--) {
    await page.keyboard.press('ArrowUp')
    expect((await cursorRow(page)).row).toBe(i)
  }
  await page.keyboard.press('ArrowUp')
  await expect(editor(page)).toHaveText('Above')

  // Whole blocks, from anywhere in them.
  await page.keyboard.press('PageDown')
  await expect(editor(page)).toContainText('Some words')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('PageDown')
  await expect(editor(page)).toHaveText('Below')
  await page.keyboard.press('PageUp')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('PageUp')
  await expect(editor(page)).toHaveText('Above')
  await page.keyboard.type(' it all')
  await expect(editor(page)).toHaveText('Above it all')
})

test('the cursor goes where the block was clicked', async ({ page }, info) => {
  const title = pageName(info, 'Edit click')
  await put(page.request, title, '- A [[link]] then **bold** and a longwordinthemiddle here\n')
  await page.goto(url(title))

  // Click (or tap) in the middle of a word, past a link and some bold text.
  const word = block(page, 'longword').getByText(/longword/)
  const box = (await word.boundingBox())!
  const range = await word.evaluate((el) => {
    const r = document.createRange()
    const text = el.lastChild!
    const at = text.textContent!.indexOf('longword')
    r.setStart(text, at)
    r.setEnd(text, at + 'longwordinthemiddle'.length)
    const rect = r.getBoundingClientRect()
    return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 }
  })
  expect(range.x).toBeGreaterThan(box.x)
  if (info.project.use.hasTouch) await page.touchscreen.tap(range.x, range.y)
  else await page.mouse.click(range.x, range.y)

  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('|')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  const saved = (await (await page.request.get(api(title))).json()).content as string
  // The cursor was inside the word, a few letters either side of its middle.
  expect(saved).toMatch(/^- A \[\[link\]\] then \*\*bold\*\* and a longword\w*\|\w+ here\n$/)
  const [left] = saved.split('|')
  const inWord = left.length - left.lastIndexOf(' ') - 1
  expect(inWord).toBeGreaterThanOrEqual(7)
  expect(inWord).toBeLessThanOrEqual(12)
})

/**
 * Clicks (or taps, on touch devices) the right half of character `index` of
 * the first text node under `locator` that contains `word`, so the caret
 * lands just after that character.
 */
async function clickAfterChar(page: Page, info: TestInfo, locator: Locator, word: string, index: number) {
  const point = await locator.evaluate(
    (el, [word, index]) => {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
      let node: Node | null
      while ((node = walker.nextNode()) && !node.textContent!.includes(word as string));
      const at = node!.textContent!.indexOf(word as string) + (index as number)
      const r = document.createRange()
      r.setStart(node!, at)
      r.setEnd(node!, at + 1)
      const rect = r.getBoundingClientRect()
      return { x: rect.x + rect.width * 0.75, y: rect.y + rect.height / 2 }
    },
    [word, index],
  )
  if (info.project.use.hasTouch) await page.touchscreen.tap(point.x, point.y)
  else await page.mouse.click(point.x, point.y)
}

test('backspace after a click deletes the clicked character', async ({ page }, info) => {
  const title = pageName(info, 'Edit click delete')
  await put(page.request, title, '- A [[link]] then **bold** and a longwordinthemiddle here\n')
  await page.goto(url(title))
  const body = block(page, 'longword')
  const content = async () => (await (await page.request.get(api(title))).json()).content as string

  // Inside bold text, past a link: the "l" of "bold".
  await clickAfterChar(page, info, body, 'bold', 2)
  await expect(editor(page)).toBeFocused()
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  expect(await content()).toBe('- A [[link]] then **bod** and a longwordinthemiddle here\n')

  // Mid-word in plain text after the bold: the "i" of "inthemiddle".
  await clickAfterChar(page, info, body, 'longwordinthemiddle', 8)
  await expect(editor(page)).toBeFocused()
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  expect(await content()).toBe('- A [[link]] then **bod** and a longwordnthemiddle here\n')
})

test('edit a task from its banner', async ({ page }, info) => {
  const title = pageName(info, 'Edit task')
  await put(page.request, title, 'type:: task\nnext:: Book the [[Hotel]]\ndeadline:: 2027-01-10\n\n- Notes\n')
  await page.goto(url(title))
  const banner = page.getByRole('region', { name: 'Task' })
  await expect(banner).toContainText('Waiting')

  // Clicking the deadline edits the task's properties, at the end of its line.
  await banner.getByText('2027-01-10').click()
  await expect(banner).toBeHidden()
  await expect(editor(page)).toBeFocused()
  await shot(page, 'edit-task-banner.png')

  // Autosaving leaves a new line alone while the editor is open.
  await page.keyboard.press('Enter')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-task-new-line.png')
  await page.keyboard.press('Backspace')

  for (let i = 0; i < '2027-01-10'.length; i++) await page.keyboard.press('Backspace')
  await page.keyboard.type('2026-12-01')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  // Overdue now: the banner says so straight away.
  await expect(banner).toContainText('Needs attention')
  await expect(banner).toContainText('Deadline passed')
  await shot(page, 'edit-task-updated.png')
  const saved = (await (await page.request.get(api(title))).json()).content
  expect(saved).toBe('type:: task\nnext:: Book the [[Hotel]]\ndeadline:: 2026-12-01\n\n- Notes\n')
})

test('a deadline typed in words becomes a date', async ({ page }, info) => {
  const title = pageName(info, 'Edit deadline')
  // A spark: listed last on the tasks page, so it doesn't move the item another test takes a screenshot of.
  await put(page.request, title, 'type:: spark\nnext:: Book the [[Hotel]]\ndeadline:: \n\n- Notes\n')
  await page.goto(url(title))
  const banner = page.getByRole('region', { name: 'Spark' })
  await banner.getByText('SPARK').click()
  await page.keyboard.type('in 20 days')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-deadline-words.png')
  await page.keyboard.press('Escape')
  await expect(banner).toContainText('2027-01-13')
  await page.mouse.move(0, 0)
  await shot(page, 'edit-deadline-date.png')
  const saved = (await (await page.request.get(api(title))).json()).content
  expect(saved).toBe('type:: spark\nnext:: Book the [[Hotel]]\ndeadline:: 2027-01-13\n\n- Notes\n')
})

test('a page just made a task is on the tasks page', async ({ page }, info) => {
  const title = pageName(info, 'New task')
  await put(page.request, title, 'type:: note\n')
  await page.goto(url(title))
  await page.getByText('note', { exact: true }).click()
  await page.keyboard.press('ControlOrMeta+A')
  await page.keyboard.type('type:: task')
  await page.keyboard.press('Enter')
  await page.keyboard.type('next:: Call')
  await page.keyboard.press('Enter')
  await page.keyboard.type('deadline:: 28/12/2026')
  // Straight on, before it's autosaved.
  await page.getByRole('link', { name: 'Tasks', exact: true }).filter({ visible: true }).first().click()
  const item = page.locator('.task-item').filter({ hasText: title })
  await expect(item).toContainText('28/12/2026 · in 4 days')
  await page.mouse.move(0, 0)
  await expect(item).toHaveScreenshot('task-just-added.png')
})

test('switch a to-do on the tasks page', async ({ page }, info) => {
  const title = pageName(info, 'Errands')
  const content = '- Weekend\n\t- LATER buy [[paint]]\n\t- TODO call Bob\n'
  await put(page.request, title, content)
  // Without what the other projects add meanwhile: it would move the list by fractions of a pixel.
  await page.route('**/api/tasks', (route) => route.fulfill({ json: { attention: [], waiting: [], blocked: [], sparks: [] } }))
  await page.route('**/api/todos?*', async (route) => {
    const response = await route.fetch()
    const groups = (await response.json()).groups.filter((g: { title: string }) => g.title === title)
    const total = groups.reduce((n: number, g: { blocks: unknown[] }) => n + g.blocks.length, 0)
    await route.fulfill({ json: { groups, total } })
  })
  await page.goto('/tasks')
  const saved = async () => (await (await page.request.get(api(title))).json()).content
  const group = page.locator('.todos .backlink-group').filter({ hasText: title })

  await group.getByRole('button', { name: 'LATER' }).click()
  await group.getByRole('button', { name: 'NOW' }).click()
  await group.getByRole('button', { name: 'TODO' }).click()
  await expect.poll(saved).toBe('- Weekend\n\t- DONE buy [[paint]]\n\t- DOING call Bob\n')
  // It stays until the page is left, so that a mistake can be corrected.
  await page.mouse.move(0, 0)
  await expect(group).toHaveScreenshot('todo-switched.png')
  await group.getByRole('button', { name: 'DONE' }).click()
  await group.getByRole('button', { name: 'DOING' }).click()
  await expect.poll(saved).toBe('- Weekend\n\t- LATER buy [[paint]]\n\t- DONE call Bob\n')

  await page.reload()
  await expect(group.getByRole('button')).toHaveText(['LATER'])
  await page.unrouteAll({ behavior: 'ignoreErrors' }) // one may still be on its way
})

test('mark a task done and reopen it', async ({ page }, info) => {
  const title = pageName(info, 'Finish task')
  const alias = pageName(info, 'Finish alias')
  const notes = pageName(info, 'Finish notes')
  await put(page.request, title, `alias:: ${alias}\ntype:: task\nnext:: Tidy up\ndeadline:: 2027-01-10\n\n- Notes\n`)
  await put(page.request, notes, `- By title: [[${title}]]\n- By alias: [[${alias}]]\n`)
  await page.goto(url(title))
  const banner = page.getByRole('region', { name: 'Task' })
  await banner.getByRole('button', { name: 'Mark done' }).click()
  await expect(banner).toContainText('Done')
  await expect(banner.getByRole('button', { name: 'Reopen' })).toBeEnabled()
  await page.mouse.move(0, 0)
  await shot(page, 'task-marked-done.png')
  const saved = await (await page.request.get(api(title))).json()
  expect(saved.path).toBe(`done/${title}.md`)

  // Links by title and by alias still open it, and have their badge.
  await page.goto(url(notes))
  await expect(page.locator('main .to-task')).toHaveText([title, alias])
  await page.getByRole('link', { name: alias }).click()
  await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible()
  await expect(banner).toContainText('Done')

  // Undo.
  await banner.getByRole('button', { name: 'Reopen' }).click()
  await expect(banner).toContainText('Waiting')
  await page.mouse.move(0, 0)
  await shot(page, 'task-reopened.png')
  const reopened = await (await page.request.get(api(title))).json()
  expect(reopened.path).toBe(`pages/${title}.md`)
  expect(reopened.content).toBe(saved.content)
})

test('links to tasks have a badge', async ({ page }, info) => {
  const title = pageName(info, 'Task links')
  await put(
    page.request,
    title,
    'tags:: Tax return, errands\n\n- Blocked by [[Plan trip]] and [[Project Alpha]]\n\t- DONE wrap up [[Buy gifts]] for the party\n- Ask about #[[Renew passport]], then **call**\n- Some day: [[Build a treehouse]]\n',
  )
  await page.goto(url(title))
  await expect(page.locator('main .to-spark')).toHaveText(['Build a treehouse'])
  await expect(page.locator('main .to-task')).toHaveText(['Tax return', 'Plan trip', 'Buy gifts', '#Renew passport'])
  await shot(page, 'task-links.png')

  // The badge isn't text: a click after it still lands where it should.
  await clickAfterChar(page, info, block(page, 'Ask about'), 'call', 1)
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('|')
  await expect(editor(page)).toHaveText('Ask about #[[Renew passport]], then **ca|ll**')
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

test('autocomplete names without a page yet', async ({ page }, info) => {
  // Other tests link to names of their own on this server.
  await page.route('**/api/unwritten', (r) => r.fulfill({ json: ['Garden', 'Gardening tools'] }))
  const title = pageName(info, 'Edit unwritten')
  await put(page.request, title, '- Links: \n')
  await page.goto(url(title))
  await block(page, 'Links').click()
  await page.keyboard.press('End')
  await page.keyboard.type('[[gard')
  await expect(page.getByRole('option', { name: 'Gardening tools' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-autocomplete-unwritten.png')
  await page.clock.setFixedTime(FROZEN_NOW.getTime() + 1000)
  await page.keyboard.press('Enter')
  await expect(editor(page)).toHaveText('Links: [[Garden]]')

  // For real: a name just used is offered in the next block.
  await page.unroute('**/api/unwritten')
  const name = `Orchard ${info.project.name}`
  await page.keyboard.type(` and [[${name}]]`)
  const listed = page.waitForResponse('**/api/unwritten')
  await page.keyboard.press('Enter')
  await listed
  await page.keyboard.type(`[[${name.slice(0, -1)}`)
  await expect(page.getByRole('option', { name })).toBeVisible()
})

test('autocomplete adds related pages', async ({ page }, info) => {
  // The provider is replaced here; crates/tome/tests/related.rs tests the server.
  await page.route('**/api/related?*', (route) => {
    const q = new URL(route.request().url()).searchParams.get('q')
    return route.fulfill({ json: q === 'trip' ? ['Books/Fiction', 'Renew passport'] : ['Plan trip', 'Renew passport'] })
  })
  // `#trip` itself gets listed once a test has saved it.
  await page.route('**/api/unwritten', (r) => r.fulfill({ json: [] }))
  const title = pageName(info, 'Edit related')
  await put(page.request, title, '- Links: \n')
  await page.goto(url(title))
  await block(page, 'Links').click()
  await page.keyboard.press('End')
  await page.keyboard.type('#trip')
  await expect(page.getByRole('option', { name: 'Renew passport' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-related.png')

  // Nothing matches by name: what was typed comes first.
  await page.keyboard.press('Escape')
  for (let i = 0; i < 5; i++) await page.keyboard.press('Backspace')
  await page.keyboard.type('[[vacation')
  await expect(page.getByRole('option', { name: 'Renew passport' })).toBeVisible()
  await expect(page.getByRole('option', { selected: true })).toContainText('vacation')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-related-only.png')
  await page.clock.setFixedTime(FROZEN_NOW.getTime() + 1000)
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(editor(page)).toHaveText('Links: [[Plan trip]]')
})

test('create a page by writing in it', async ({ page }, info) => {
  const title = pageName(info, 'Brand new page')
  await page.goto(url(title))
  await page.getByRole('button', { name: /doesn't exist yet/ }).click()
  await page.keyboard.type('Hello from a new page')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await page.getByRole('button', { name: info.project.use.isMobile ? 'Menu' : 'Pages' }).click()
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
  await expect(editor(page)).toBeHidden()
  await expect(page.getByRole('status')).toHaveText('Saved (merged with changes made elsewhere)')
  await expect(block(page, 'changed elsewhere')).toBeVisible()
  await shot(page, 'edit-merged.png')
})

test('nothing moves while typing, also when the page changed elsewhere', async ({ page }, info) => {
  const title = pageName(info, 'Edit undisturbed')
  await put(page.request, title, '- Mine\n- Last\n')
  await page.goto(url(title))
  await block(page, 'Mine').click()
  await put(page.request, title, '- Added elsewhere\n- Mine\n- Last\n')

  // New lines at the end of the block, with the cursor after them.
  await page.keyboard.press('End')
  await page.keyboard.type(' one')
  await page.keyboard.press('Shift+Enter')
  await page.keyboard.press('Shift+Enter')
  await expect(page.getByRole('status')).toHaveText('Saved (merged with changes made elsewhere)')
  await page.waitForTimeout(400) // longer than it takes to show changes when nothing is edited
  await expect(block(page, 'Added elsewhere')).toBeHidden()
  await page.keyboard.type('two')
  await expect(editor(page).locator('.cm-line')).toHaveText(['Mine one', '', 'two'])
  await shot(page, 'edit-undisturbed.png')

  await page.keyboard.press('Escape')
  await expect(block(page, 'Added elsewhere')).toBeVisible()
  const saved = await (await page.request.get(api(title))).json()
  expect(saved.content).toBe('- Added elsewhere\n- Mine one\n\n  two\n- Last\n')
})

test('both versions of a block are kept, with a notice', async ({ page }, info) => {
  const title = pageName(info, 'Edit twice')
  await put(page.request, title, '- Meet on Monday\n- Untouched\n')
  await page.goto(url(title))
  await expect(block(page, 'Meet on Monday')).toBeVisible()
  await put(page.request, title, '- Meet on Friday\n- Untouched\n- Added elsewhere\n')

  await block(page, 'Meet on Monday').click()
  await page.keyboard.press('End')
  for (let i = 0; i < 'Monday'.length; i++) await page.keyboard.press('Backspace')
  await page.keyboard.type('Tuesday')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('status')).toHaveText('Saved. Also changed elsewhere: both versions kept')
  await expect(block(page, 'Meet on Friday')).toBeVisible()
  await expect(block(page, 'Meet on Tuesday')).toBeVisible()
  await shot(page, 'edit-both-versions.png')
})

test('conflicting edits are shown with a banner', async ({ page }, info) => {
  const title = pageName(info, 'Edit conflict')
  const { version } = await put(page.request, title, 'owner:: nobody\n\n- Original\n')
  // Markers are only left where there's no block to keep twice.
  await put(page.request, title, 'owner:: the phone\n\n- Original\n', version)
  await put(page.request, title, 'owner:: the laptop\n\n- Original\n', version)
  await page.goto(url(title))
  await expect(page.getByRole('region', { name: 'Conflict' })).toBeVisible()
  await shot(page, 'edit-conflict.png')
})

test('delete joins blocks, a click below adds one, and leaving removes empty ones', async ({ page, isMobile }, info) => {
  const title = pageName(info, 'Edit below')
  await put(page.request, title, '- One\n-\n- Two\n')
  await page.goto(url(title))
  const content = async () => (await (await page.request.get(api(title))).json()).content as string

  // Delete in the empty block, which can be clicked like the others.
  await expect(page.locator('.block-body')).toHaveCount(3)
  const heights = await page.locator('.block-body').evaluateAll((all) => all.map((e) => e.getBoundingClientRect().height))
  expect(heights[1]).toBeCloseTo(heights[0], 0)
  await page.locator('.block-body').nth(1).click()
  await expect(editor(page)).toHaveText('')
  await page.keyboard.press('Delete')
  await expect(editor(page)).toHaveText('Two')

  // Far below the text, near the end of the window, while editing.
  const { width, height } = page.viewportSize()!
  const x = isMobile ? width / 2 : 600
  if (isMobile) await page.touchscreen.tap(x, height - 120)
  else await page.mouse.click(x, height - 40)
  await expect(editor(page)).toHaveText('')
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('Three')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'edit-below.png')
  expect(await content()).toBe('- One\n- Two\n- Three\n-\n-\n')

  await page.locator(isMobile ? '.topbar' : '.sidebar').getByRole('link', { name: 'Search' }).click()
  await expect.poll(content).toBe('- One\n- Two\n- Three\n')
})

test("Today opens today's journal ready to type", async ({ page, isMobile }) => {
  await page.goto('/')
  await page.locator(isMobile ? '.topbar' : '.sidebar').getByRole('link', { name: 'Today', exact: true }).click()
  await expect(page).toHaveURL(/\/today$/)
  await expect(page.getByRole('heading', { level: 1, name: '2026/12/24' })).toBeVisible()
  await expect(editor(page)).toBeFocused()
  await shot(page, 'today.png')
})

test('rename a page, with the links to it', async ({ page, isMobile }, info) => {
  const [title, other, now] = [pageName(info, 'Zoo'), pageName(info, 'Outings'), pageName(info, 'Animal park')]
  await put(page.request, title, `- Open every day\n- Home of [[${title}/Apes]]\n`)
  await put(page.request, `${title}/Apes`, '- Bananas\n')
  await put(page.request, other, `- Went to [[${title}]] with Anna\n`)
  await page.goto(url(title))
  await page.getByRole('button', { name: title }).click()
  const input = page.getByRole('textbox', { name: 'Title' })
  await input.fill('Fix bike')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('alert')).toHaveText('Not renamed: there is already a page called Fix bike')
  await page.mouse.move(0, 0)
  await shot(page, 'rename.png')

  await input.fill(now)
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: now })).toBeVisible()
  await expect(page).toHaveURL(url(now))
  await expect(page.locator('.backlinks')).toContainText(`Went to ${now} with Anna`)
  if (!isMobile) await page.mouse.move(0, 0)
  await shot(page, 'renamed.png')
  await block(page, 'Home of').getByRole('link').click()
  await expect(block(page, 'Bananas')).toBeVisible()

  await page.goto(url(title))
  await expect(page.getByText('This page was renamed to')).toBeVisible()
  await shot(page, 'renamed-old-name.png')
})

test('spelling is corrected once a block is left', async ({ page }, info) => {
  const title = pageName(info, 'Spelling')
  await put(page.request, title, '- Things to do\n')
  await page.goto(url(title))
  await block(page, 'Things to do').click()
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Ask **Bob** about teh zorbling, tommorow')
  await page.keyboard.press('Enter')
  await page.keyboard.type('Still teh one being written')
  await expect(page.locator('.spelling')).toHaveText(['the', 'zorbling', 'tomorrow'])
  await expect(editor(page)).toHaveText('Still teh one being written')
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'spelling-corrected.png')

  await page.locator('.misspelt').click()
  await page.mouse.move(0, 0)
  await expect(page.getByRole('group', { name: 'Spelling of zorbling' })).toBeVisible()
  await expect(page.locator('.spelling')).toHaveCount(4) // the last one was left with the click
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'spelling-suggestions.png')
  await page.keyboard.press('Enter')
  await expect(page.locator('.misspelt')).toHaveCount(0)

  // What was corrected can be put back. (Not kept as a word: the other projects use this server too.)
  await page.route('**/api/words', (route) => route.fulfill({ json: null }))
  await expect(page.getByRole('status')).toHaveText('Saved')
  await page.locator('.corrected').first().click()
  await shot(page, 'spelling-back.png')
  await page.getByRole('button', { name: 'Back to “teh”, and keep it' }).click()
  await expect(block(page, 'Ask Bob about teh ')).toBeVisible()
  await expect(page.getByRole('status')).toHaveText('Saved')
  const saved = await (await page.request.get(api(title))).json()
  expect(saved.content).toMatch(/^- Things to do\n- Ask \*\*Bob\*\* about teh \w+, tomorrow\n- Still the one being written\n$/)
})

test('drag a block by its dot, and undo', async ({ page }, info) => {
  const title = pageName(info, 'Drag')
  const before = '- Groceries\n\t- Milk\n\t- Bread\n- Call the plumber\n- Weekend plans\n\t- Hike\n'
  await put(page.request, title, before)
  await page.goto(url(title))
  const dot = async (text: string) => {
    const item = page.locator('.block').filter({ has: page.locator(':scope > .block-body', { hasText: text }) }).last()
    const box = (await item.locator('> .handle').boundingBox())!
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  }
  const from = await dot('Call the plumber')
  const to = await dot('Hike')
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(from.x + 10, to.y + 5)
  await page.mouse.move(to.x, to.y + 5)
  await expect(page.locator('.drop')).toBeVisible()
  await shot(page, 'drag.png')
  await page.mouse.up()
  await page.mouse.move(0, 0)
  await expect(page.getByRole('status')).toHaveText('Saved')
  await shot(page, 'dragged.png')
  const content = async () => (await (await page.request.get(api(title))).json()).content
  expect(await content()).toBe('- Groceries\n\t- Milk\n\t- Bread\n- Weekend plans\n\t- Hike\n\t- Call the plumber\n')

  await page.getByRole('button', { name: 'Undo the last change' }).click()
  await expect(page.getByRole('button', { name: 'Undo the last change' })).toHaveCount(0)
  await expect.poll(content).toBe(before)
})

test('related notes show next to the text, and never move it', async ({ page, isMobile }, info) => {
  test.skip(isMobile, 'only in wide windows')
  // The provider is replaced here; crates/tome/tests/related.rs tests the server.
  const fragment = (title: string, breadcrumbs: string[], text: string) => ({
    title,
    kind: 'page',
    journal_date: null,
    blocks: [{ line: 1, breadcrumbs, text, properties: [] }],
  })
  const long = 'The plumber needs the size of the sink two weeks ahead. '.repeat(8)
  const found = [
    fragment('Budget', ['Renovation'], '14,000 left for the kitchen, without the appliances'),
    fragment('Kitchen', [], 'Decided on the **oak** worktop, the stone one is too heavy, see [[Budget]]'),
    fragment('Plumber', ['Calls', 'November'], long),
    ...Array.from({ length: 6 }, (_, i) => fragment(`Quote ${i + 1}`, [], 'Asked for a price')),
  ]
  await page.route('**/api/ai', (r) => r.fulfill({ json: { assistant: false, embeddings: true, fragments: true, ranking: true } }))
  await page.route('**/api/fragments', (r) => r.fulfill({ json: found }))
  await page.route('**/api/ranking', (r) => r.fulfill({ json: [1, 2] }))
  await page.setViewportSize({ width: 1500, height: 800 })
  const title = pageName(info, 'Fragments')
  await put(page.request, title, '- Kitchen\n\t- Order the worktop\n- Something else\n')
  await page.goto(url(title))
  await block(page, 'Order the worktop').click()
  const text = page.locator('.blocks.root')
  const [before, width] = [await text.boundingBox(), await page.evaluate(() => document.documentElement.scrollWidth)]
  await page.keyboard.type(' this week or wait')
  const panel = page.getByRole('complementary', { name: 'Related notes' })
  await expect(panel.getByRole('heading', { name: 'Most relevant' })).toBeVisible()
  expect(await text.boundingBox()).toEqual(before)
  expect(await page.evaluate(() => [document.documentElement.scrollWidth, scrollY])).toEqual([width, 0])
  await expect(editor(page)).toBeFocused()
  await expect(page.getByRole('status')).toHaveText('Saved')
  // Without the sidebar, which lists the other projects' pages.
  const clip = { x: 225, y: 0, width: 1275, height: 800 }
  await expect(page).toHaveScreenshot('fragments.png', { clip })

  // It scrolls by itself, and a click opens the page.
  await panel.hover()
  await page.mouse.wheel(0, 2000)
  await expect.poll(() => panel.evaluate((e) => e.scrollTop)).toBeGreaterThan(0)
  expect(await page.evaluate(() => scrollY)).toBe(0)
  await panel.getByText('Asked for a price').last().click()
  await expect(page).toHaveURL(/Quote%206/)
})

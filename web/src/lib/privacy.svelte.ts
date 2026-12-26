// Privacy mode (U4, D-038): blurs the notes on screen, except the one top-level
// item being worked on, so somebody glancing at the screen can't read them.
//
// Every item that can be blurred has a key, and renders `data-veiled={veiled(key)}`.
// The CSS blurs elements with that attribute, and `revealOnClick`, on the app's
// outermost element, clears the one clicked.

const KEY = 'tracker:privacy'

export const privacy = $state({
  /** Remembered per browser, so a reload doesn't show everything. */
  on: localStorage.getItem(KEY) === '1',
  /** Key of the item that stays readable. Kept while off too, for when it's switched on. */
  open: null as string | null,
})

export function togglePrivacy() {
  privacy.on = !privacy.on
  localStorage.setItem(KEY, privacy.on ? '1' : '0')
}

/** The value of `data-veiled` for the item `key`: undefined (no attribute) when it's readable. */
export function veiled(key: string): string | undefined {
  return privacy.on && privacy.open !== key ? key : undefined
}

/**
 * Click handler for the capture phase: a click on a blurred item only makes it
 * readable (and blurs the one before), without following links or editing.
 */
export function revealOnClick(event: MouseEvent) {
  const item = (event.target as Element).closest<HTMLElement>('[data-veiled]')
  if (!item) return
  event.preventDefault()
  event.stopPropagation()
  // Ends any editing first, as that marks the edited item as the readable one.
  ;(document.activeElement as HTMLElement | null)?.blur()
  privacy.open = item.dataset.veiled!
}

/**
 * Mousedown handler for the capture phase: pressing a blurred item doesn't take
 * the focus yet. Editing would end right away, and what that removes from the
 * page (an empty block, the phone toolbar) would move the item before the click.
 */
export function holdFocus(event: MouseEvent) {
  if ((event.target as Element).closest('[data-veiled]')) event.preventDefault()
}

// Keys. Those of a page's content include its title, so that a page never opens
// with the item readable that has the same position as one on the page before.
export const propsKey = (page: string) => `${page}#props`
export const rawKey = (page: string) => `${page}#raw`
/** `root`: index of a top-level block (see `rootBlock` in lib/outline.ts). */
export const blockKey = (page: string, root: number) => `${page}#${root}`
export const searchKey = (page: string) => `search:${page}`
export const answerKey = 'answer'
export const logKey = 'log'
export const referenceKey = (page: string, line: number) => `reference:${page}#${line}`

// Markdown rendering: markdown-it plus an inline rule for LogSeq page
// references. Raw HTML is disabled, so the output is safe for {@html}.
import markdownit, { type MarkdownIt, type StateInline, type Token } from 'markdown-it'
import { badgeClass } from './pages.svelte'
import { bracket, isTagStart, tagEnd } from './refs'
import { pageHref } from './router.svelte'

export type RefMeta = { target: string; tag: boolean }

function pushRef(state: StateInline, target: string, tag: boolean) {
  const token = state.push('page_ref', '', 0)
  token.meta = { target, tag } satisfies RefMeta
}

function refRule(state: StateInline, silent: boolean): boolean {
  const { src, pos } = state
  if (src.startsWith('[[', pos)) {
    const b = bracket(src, pos)
    if (!b) return false
    if (!silent) pushRef(state, b.inner, false)
    state.pos = b.end
    return true
  }
  if (src[pos] !== '#' || !isTagStart(src, pos)) return false
  if (src.startsWith('[[', pos + 1)) {
    const b = bracket(src, pos + 1)
    if (!b) return false
    if (!silent) pushRef(state, b.inner, true)
    state.pos = b.end
    return true
  }
  const end = tagEnd(src, pos + 1)
  if (end === null) return false
  if (!silent) pushRef(state, src.slice(pos + 1, end), true)
  state.pos = end
  return true
}

function refsPlugin(md: MarkdownIt) {
  md.inline.ruler.before('link', 'page_ref', refRule)
  md.renderer.rules.page_ref = (tokens, idx) => {
    const { target, tag } = tokens[idx].meta as RefMeta
    const esc = md.utils.escapeHtml
    const label = tag ? `#${target}` : target
    const classes = ['ref', tag && 'tag', badgeClass(target)].filter(Boolean).join(' ')
    return `<a class="${classes}" href="${esc(pageHref(target))}">${esc(label)}</a>`
  }
}

export function createMarkdown(): MarkdownIt {
  // LogSeq semantics: single newlines are line breaks; no indented code blocks.
  const md = markdownit({ html: false, linkify: true, breaks: true })
  md.disable('code')
  md.use(refsPlugin)
  return md
}

export const md = createMarkdown()

/**
 * For AI answers. Without images: a note could trick the model into writing one
 * whose address holds other notes, and loading it would send them there.
 */
export const answerMd = createMarkdown().disable('image')

/** Page references as the renderer sees them (for conformance tests). */
export function renderedRefs(text: string): string[] {
  const out: string[] = []
  const walk = (tokens: Token[]) => {
    for (const t of tokens) {
      if (t.type === 'page_ref') out.push((t.meta as RefMeta).target)
      if (t.children) walk(t.children)
    }
  }
  walk(md.parse(text, {}))
  return out
}

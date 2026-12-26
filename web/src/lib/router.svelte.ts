// Minimal client-side router: `/` (home), `/today`, `/tasks`,
// `/settings`, `/search?q=<text>` and `/page/<title>`.

export type Route =
  | { name: 'home' }
  | { name: 'today' }
  | { name: 'tasks' }
  | { name: 'settings' }
  | { name: 'search'; query: string }
  | { name: 'page'; title: string }

export const location = $state({ path: window.location.pathname, search: window.location.search })

export function pageHref(title: string): string {
  return `/page/${encodeURIComponent(title)}`
}

export function parseRoute(path: string, search = ''): Route {
  if (path === '/tasks') return { name: 'tasks' }
  if (path === '/settings') return { name: 'settings' }
  if (path === '/today') return { name: 'today' }
  if (path === '/search') return { name: 'search', query: new URLSearchParams(search).get('q') ?? '' }
  const m = /^\/page\/(.+)$/.exec(path)
  if (m) {
    try {
      return { name: 'page', title: decodeURIComponent(m[1]) }
    } catch {
      return { name: 'page', title: m[1] }
    }
  }
  return { name: 'home' }
}

export function navigate(path: string) {
  if (path === location.path && !location.search) return
  history.pushState({}, '', path)
  location.path = path
  location.search = ''
  window.scrollTo(0, 0)
}

/** The page shown has another address now: Back doesn't lead to the old one. */
export function redirect(path: string) {
  history.replaceState({}, '', path)
  location.path = path
  location.search = ''
}

/** Keeps the text searched for in the URL, for reloads and for coming back from a result. */
export function setQuery(query: string) {
  location.search = query ? `?q=${encodeURIComponent(query)}` : ''
  history.replaceState({}, '', location.path + location.search)
}

window.addEventListener('popstate', () => {
  location.path = window.location.pathname
  location.search = window.location.search
})

/**
 * Click handler for a container: turns clicks on same-origin links into
 * client-side navigation. Returns true if it navigated.
 */
export function interceptLinkClick(event: MouseEvent): boolean {
  if (event.defaultPrevented || event.button !== 0) return false
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return false
  const a = (event.target as Element | null)?.closest?.('a')
  if (!a || a.target || a.origin !== window.location.origin) return false
  event.preventDefault()
  navigate(a.pathname)
  return true
}

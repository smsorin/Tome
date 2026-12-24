// Minimal client-side router: `/` (home), `/today`, `/tasks` and `/page/<title>`.

export type Route = { name: 'home' } | { name: 'today' } | { name: 'tasks' } | { name: 'page'; title: string }

export const location = $state({ path: window.location.pathname })

export function pageHref(title: string): string {
  return `/page/${encodeURIComponent(title)}`
}

export function parseRoute(path: string): Route {
  if (path === '/tasks') return { name: 'tasks' }
  if (path === '/today') return { name: 'today' }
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
  if (path === location.path) return
  history.pushState({}, '', path)
  location.path = path
  window.scrollTo(0, 0)
}

window.addEventListener('popstate', () => {
  location.path = window.location.pathname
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

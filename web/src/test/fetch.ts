import { vi } from 'vitest'

/** Stubs fetch with a map from URL to JSON body (or HTTP status number). */
export function mockFetch(routes: Record<string, unknown>) {
  const fetch = vi.fn(async (url: string) => {
    if (!(url in routes)) return new Response('not mocked', { status: 599 })
    const body = routes[url]
    return typeof body === 'number'
      ? new Response('', { status: body })
      : new Response(JSON.stringify(body))
  })
  vi.stubGlobal('fetch', fetch)
  return fetch
}

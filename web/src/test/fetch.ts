import { vi } from 'vitest'

type Handler = (body: unknown) => unknown

/**
 * Stubs fetch with a map from URL to JSON body (or HTTP status number).
 * Keys for other methods are prefixed: `PUT /api/pages/A`; their value may
 * be a function of the parsed request body.
 */
export function mockFetch(routes: Record<string, unknown>) {
  const fetch = vi.fn(async (url: string, init?: RequestInit) => {
    const method = init?.method ?? 'GET'
    const key = method === 'GET' ? url : `${method} ${url}`
    if (!(key in routes)) return new Response('not mocked', { status: 599 })
    let body = routes[key]
    if (typeof body === 'function') body = (body as Handler)(init?.body ? JSON.parse(init.body as string) : undefined)
    return typeof body === 'number'
      ? new Response(JSON.stringify({ error: `failed with ${body}` }), { status: body })
      : new Response(JSON.stringify(body))
  })
  vi.stubGlobal('fetch', fetch)
  return fetch
}

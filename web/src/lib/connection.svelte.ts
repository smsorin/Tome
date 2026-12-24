// Whether the server can be reached (O6). Set by every API call: a request
// that fails to connect means offline, any answer means online.
// `navigator.onLine` alone isn't enough: the phone can be online while the
// server (on the LAN or behind a VPN) isn't reachable.

export const connection = $state({
  online: true,
  /** Set when the server refused this device (D-034): the code to approve it with. */
  denied: null as string | null,
})

/**
 * While offline, calls `ping` every `every` ms and whenever the browser says
 * it's back online or the app is shown again. After "back online" it checks
 * once more: requests sent just before can still fail after it. Returns a function that stops it.
 */
export function retryWhileOffline(ping: () => Promise<unknown>, every = 15_000): () => void {
  const tick = () => {
    if (!connection.online && document.visibilityState !== 'hidden') ping().catch(() => {})
  }
  const timer = setInterval(tick, every)
  let again: ReturnType<typeof setTimeout> | undefined
  const back = () => {
    tick()
    clearTimeout(again)
    again = setTimeout(tick, 1000)
  }
  window.addEventListener('online', back)
  document.addEventListener('visibilitychange', tick)
  return () => {
    clearInterval(timer)
    clearTimeout(again)
    window.removeEventListener('online', back)
    document.removeEventListener('visibilitychange', tick)
  }
}

/** Runs `work` once at a time. Of what comes meanwhile, only the latest is done afterwards. */
export function latest<T>(work: (arg: T) => Promise<void>): (arg: T) => Promise<void> {
  let busy = false
  let next: { arg: T } | null = null
  return async function run(arg) {
    if (busy) {
      next = { arg }
      return
    }
    busy = true
    await work(arg).finally(() => (busy = false))
    if (next) {
      arg = next.arg
      next = null
      await run(arg)
    }
  }
}

/** How many words are in only one of the two texts. */
export function wordsChanged(a: string, b: string): number {
  const count = new Map<string, number>()
  const words = (text: string) => text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []
  for (const w of words(a)) count.set(w, (count.get(w) ?? 0) + 1)
  for (const w of words(b)) count.set(w, (count.get(w) ?? 0) - 1)
  return [...count.values()].reduce((sum, n) => sum + Math.abs(n), 0)
}

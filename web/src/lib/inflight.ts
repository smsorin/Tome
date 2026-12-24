// Saves and syncs being written or sent, so tests can wait for all of them
// to finish (an unmounted page still saves; a sync outlives its trigger). Kept apart from saver.svelte.ts, so
// test-setup.ts can import it without loading the Saver and what it imports.

const inflight = new Set<Promise<unknown>>()

/** Tracks `work` until it settles; returns it. */
export function track<T>(work: Promise<T>): Promise<T> {
  inflight.add(work)
  void work.finally(() => inflight.delete(work))
  return work
}

/** Resolves once nothing tracked is still running. */
export async function allSettled(): Promise<void> {
  while (inflight.size) await Promise.all(inflight)
}

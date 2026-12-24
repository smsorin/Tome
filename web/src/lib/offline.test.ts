import { afterEach, describe, expect, it, vi } from 'vitest'
import { forgetAll, prune, recall, remember, resetStore } from './offline'

afterEach(() => {
  vi.unstubAllGlobals()
  resetStore()
})

describe('offline copies', () => {
  it('stores and recalls data by key', async () => {
    expect(await recall('/api/pages')).toBeUndefined()
    await remember('/api/pages', [{ title: 'A' }])
    expect(await recall('/api/pages')).toEqual([{ title: 'A' }])
    await remember('/api/pages', [])
    expect(await recall('/api/pages')).toEqual([])
    await forgetAll()
    expect(await recall('/api/pages')).toBeUndefined()
  })

  it('prunes all but the most recently stored entries', async () => {
    await remember('old', 1, 100)
    await remember('newest', 2, 300)
    await remember('middle', 3, 200)
    await prune(5)
    expect(await recall('old')).toBe(1)
    await prune(2)
    expect(await recall('old')).toBeUndefined()
    expect(await recall('middle')).toBe(3)
    expect(await recall('newest')).toBe(2)
  })

  it('works without storage, just without copies', async () => {
    resetStore()
    vi.stubGlobal('indexedDB', {
      open() {
        throw new Error('no storage here')
      },
    })
    await expect(remember('a', 1)).resolves.toBeUndefined()
    await expect(recall('a')).resolves.toBeUndefined()
    await expect(prune(0)).resolves.toBeUndefined()
  })
})

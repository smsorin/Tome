import { fireEvent, render, screen } from '@testing-library/svelte'
import { afterEach, expect, it, vi } from 'vitest'
import { mockFetch } from '../test/fetch'
import CleanUp from './CleanUp.svelte'

afterEach(() => vi.unstubAllGlobals())
const click = (name: string) => fireEvent.click(screen.getByRole('button', { name }))

it('says how many empty bullets there are before removing them', async () => {
  const some = { bullets: 1204, pages: 1 }
  const fetch = mockFetch({ '/api/empty-bullets': some, 'PUT /api/empty-bullets': some })
  render(CleanUp)
  await click('Look for them')
  expect(await screen.findByRole('status')).toHaveTextContent('Found 1,204 empty bullets on 1 page.')
  await click('Cancel')
  expect(screen.queryByRole('status')).toBeNull()
  await click('Look for them')
  await screen.findByRole('status')
  expect(fetch.mock.calls.some(([, init]) => init?.method === 'PUT')).toBe(false)
  await click('Remove them')
  expect(await screen.findByText('Removed 1,204 empty bullets on 1 page.')).toBeInTheDocument()
  expect(screen.queryByRole('button', { name: 'Remove them' })).toBeNull()

  mockFetch({ '/api/empty-bullets': { bullets: 0, pages: 0 } })
  await click('Look for them')
  expect(await screen.findByText('There are none.')).toBeInTheDocument()
  mockFetch({ '/api/empty-bullets': 500 })
  await click('Look for them')
  expect(await screen.findByRole('alert')).toHaveTextContent('500')
})

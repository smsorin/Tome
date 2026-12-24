// The page list (sidebar, autocomplete), reloaded when a save creates a page.
import { api, type PageSummary } from './api'

export const pageList = $state({ pages: [] as PageSummary[], error: null as string | null })

export function loadPages(): Promise<void> {
  return api.pages().then(
    (p) => {
      pageList.pages = p
      pageList.error = null
    },
    (e: unknown) => {
      pageList.error = String(e)
    },
  )
}

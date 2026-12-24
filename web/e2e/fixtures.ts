import { test as base, expect } from '@playwright/test'

// Every visual test runs with a frozen clock so anything date-dependent
// ("today", relative times) renders identically on every run.
export const FROZEN_NOW = new Date('2026-12-24T10:00:00Z')

export const test = base.extend({
  page: async ({ page }, use) => {
    await page.clock.setFixedTime(FROZEN_NOW)
    await use(page)
  },
})

export { expect }

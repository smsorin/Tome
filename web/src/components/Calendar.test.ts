import { fireEvent, render, screen } from '@testing-library/svelte'
import { describe, expect, it } from 'vitest'
import type { PageSummary } from '../lib/api'
import Calendar from './Calendar.svelte'

const journal = (date: string, color: string | null = null): PageSummary => ({
  id: date,
  title: date.replaceAll('-', '/'),
  kind: 'journal',
  path: `journals/${date.replaceAll('-', '_')}.md`,
  journal_date: date,
  color,
  edited: null,
  mentioned: null,
})

const days = () =>
  [...document.querySelectorAll('.cal-day')].map((d) => [d.textContent, d.className.replace('cal-day', '').trim()])

describe('Calendar', () => {
  it("shows today's month: today filled in, journal days tinted or in their color", () => {
    render(Calendar, {
      journals: [journal('2026-12-11', '#d97706'), journal('2026-12-20'), journal('2026-11-30')],
      today: '2026-12-24',
    })
    expect(screen.getByText('December 2026')).toBeInTheDocument()
    expect(screen.getAllByText(/^(Mo|Tu|We|Th|Fr|Sa|Su)$/).map((e) => e.textContent).join(' ')).toBe(
      'Mo Tu We Th Fr Sa Su',
    )
    // 1 December 2026 is a Tuesday: one blank before it.
    expect(document.querySelector('.cal-grid')!.children[7].textContent).toBe('')
    expect(days()).toHaveLength(31)

    const colored = screen.getByRole('link', { name: '2026/12/11' })
    expect(colored).toHaveClass('journal', 'colored')
    expect(colored.style.getPropertyValue('--day')).toBe('#d97706')
    expect(colored).toHaveAttribute('href', '/page/2026%2F12%2F11')
    expect(screen.getByRole('link', { name: '2026/12/20' })).not.toHaveClass('colored')
    // No journal yet today: it still opens today's (new) journal.
    const today = screen.getByRole('link', { name: "Today's journal" })
    expect(today).toHaveTextContent('24')
    expect(today).toHaveAttribute('href', '/today')
    expect(screen.getAllByRole('link')).toHaveLength(3)
  })

  it('moves between months', async () => {
    render(Calendar, { journals: [journal('2026-11-30'), journal('2027-01-01', 'teal')], today: '2026-12-24' })
    await fireEvent.click(screen.getByRole('button', { name: 'Previous month' }))
    expect(screen.getByText('November 2026')).toBeInTheDocument()
    expect(screen.getByRole('link', { name: '2026/11/30' })).toHaveTextContent('30')
    expect(screen.queryByRole('link', { name: "Today's journal" })).toBeNull()

    await fireEvent.click(screen.getByRole('button', { name: 'Next month' }))
    await fireEvent.click(screen.getByRole('button', { name: 'Next month' }))
    expect(screen.getByText('January 2027')).toBeInTheDocument()
    // 1 January 2027 is a Friday.
    expect(document.querySelector('.cal-grid')!.children[7 + 4]).toHaveClass('colored')
  })

  it("marks today's journal, keeping its color", () => {
    render(Calendar, { journals: [journal('2026-12-24', 'teal')], today: '2026-12-24' })
    expect(screen.getByRole('link', { name: '2026/12/24' })).toHaveClass('journal', 'colored', 'is-today')
  })
})

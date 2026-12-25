// The last question to the AI about the notes (D-046). Kept outside the search
// page, so that the answer is still there, or still on its way, when coming back
// from a page: asking again would cost money.
import { api, type NotesAnswer } from './api'

type Asked = { question: string; answer: NotesAnswer | null; error: string | null }

export const asked = $state<{ last: Asked | null }>({ last: null })

export const waiting = (a: Asked) => a.answer === null && a.error === null

export async function ask(question: string): Promise<void> {
  if (asked.last?.question === question && waiting(asked.last)) return
  asked.last = { question, answer: null, error: null }
  const mine = asked.last // a later question replaces it, and this answer is dropped
  try {
    mine.answer = await api.ask(question)
  } catch (e) {
    mine.error = String(e)
  }
}

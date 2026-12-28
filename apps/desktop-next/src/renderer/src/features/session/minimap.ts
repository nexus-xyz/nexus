import type { Row } from '@/models/sessions'
import type { Mark } from './components/Minimap'

const LIMIT = 90
const NONE = 'No text'
const first = (text: string) => {
  const line = text.trim().split('\n')[0] ?? ''
  return line.length > LIMIT ? `${line.slice(0, LIMIT)}…` : line
}

/** What the rows that stream or are being sent add: an answer's first line, and marks of their own. */
export function tailOf(tail: readonly Row[]): { answer: string; marks: Mark[] } {
  const answer = tail.find((row) => row.kind === 'text')
  return { answer: answer?.kind === 'text' ? first(answer.text) : '', marks: marksOf(tail) }
}
export function withTail(marks: Mark[], { answer, marks: more }: { answer: string; marks: Mark[] }): Mark[] {
  const last = marks.at(-1)
  const answered = last && answer && last.answer === NONE ? [...marks.slice(0, -1), { ...last, answer }] : marks
  return more.length ? [...answered, ...more] : answered
}

/** The person's messages with the first line of what answered each, for the rail. */
export function marksOf(rows: readonly Row[]): Mark[] {
  const marks: Mark[] = []
  for (const row of rows) {
    if (row.kind === 'user' && !row.from) marks.push({ key: row.key, you: first(row.text) || (row.images.length ? 'Attachment' : 'No text'), answer: '' })
    else if (row.kind === 'text' && marks.length && !marks.at(-1)!.answer) marks.at(-1)!.answer = first(row.text)
  }
  return marks.map((one) => ({ ...one, answer: one.answer || NONE }))
}

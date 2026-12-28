import type { Row } from '@/models/sessions'
import type { Anchor } from '@shared/rest/pages'

// Nexus's answers in a page's comments (GPUI page_comment_answers.rs). Each thread talks to one side chat of the
// session, and every message there names its comment, so the thread reads its answers back from the side chat. A side
// chat only reads: when a comment asks for a change, the answer says so, and the change goes to the session.

export type Answer = { state: 'working' } | { state: 'answered'; text: string; change: boolean } | { state: 'failed'; why: string }
export interface AskedPage {
  id: string
  title: string
  version: number
}

const CHANGE = '[change for the session]'
const about = ({ title, id, version }: AskedPage) => `A comment on the Nexus page "${title}" (${id}${version ? `, version ${version}` : ''})`

/** The message a comment sends to its thread's side chat. */
export function prompt(page: AskedPage, comment: string, text: string, { quote, pin }: Anchor = {}): string {
  const on = quote?.trim() ? `It is on this passage: "${quote.trim()}"\n` : pin ? `It is on the board "${pin.board}"${pin.layer ? `, on "${pin.layer}"` : ''}.\n` : ''
  return `[page comment ${comment}]\n${about(page)}. ${on}Answer it as a reply in its comment thread: short and plain, no headings. Read the page with getPageSource when you need it.\nIf it asks to change the page, you cannot change it here: say in a sentence or two what will change, then end with this line alone: ${CHANGE}\n\n${text}`
}

/** What the session is asked when a comment asks for a change. */
export function changeRequest(page: AskedPage, text: string, answer: string): string {
  const quoted = text.split('\n').map((line) => `> ${line}`).join('\n')
  return `${about(page)} asks for a change. Read the latest version with getPageSource, make the change, and save it with writePageVersion.\n\nThe comment:\n${quoted}\n\nWhat the comment's side chat says will change:\n${answer}`
}

/** The answers in a side chat, by the comment they are for. What the person typed there themselves answers none. */
export function answersIn(rows: readonly Row[]): Map<string, Answer> {
  const answers = new Map<string, Answer>()
  let open: { comment: string; said: string[]; why?: string } | undefined
  const close = (status?: string) => {
    if (!open) return
    const { comment, said, why } = open
    open = undefined
    const whole = said.join('\n\n')
    const text = whole.replaceAll(CHANGE, '').trim()
    if (status === undefined) answers.set(comment, { state: 'working' })
    else if (text) answers.set(comment, { state: 'answered', text, change: whole.includes(CHANGE) })
    else answers.set(comment, { state: 'failed', why: why ?? (status === 'interrupted' ? 'It was stopped.' : "Nexus didn't answer.") })
  }
  for (const row of rows) {
    if (row.kind === 'user') {
      // A message that came into a running turn: the one before it has what was said until then.
      close('completed')
      const comment = /^\[page comment (\S+)\]/.exec(row.text)?.[1]
      if (!comment) continue
      if (row.sending === 'failed') answers.set(comment, { state: 'failed', why: row.error ?? "Your comment wasn't sent." })
      else open = { comment, said: [] }
    } else if (open && row.kind === 'text') open.said.push(row.text)
    else if (open && row.kind === 'note' && row.tone === 'error') open.why = row.text
    else if (open && row.kind === 'end') {
      open.why ??= row.error
      close(row.status)
    }
  }
  close()
  return answers
}

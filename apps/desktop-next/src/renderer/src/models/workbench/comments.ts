import { bySession, kept } from '../kept'
import { scopedStore } from '../scope'

// Comments on lines of a diff. They wait by the composer as chips, and go ahead of the next message as Markdown the
// agent reads: the same text as the desktop app's (nexus-workbench/src/diff_comment.rs).

export interface Comment {
  id: string
  path: string
  /** `line 12`, `lines 12-14`, `removed line 3 of commit a1b2c3d`. */
  range: string
  /** The picked diff, kept so a later change cannot alter it. */
  quote: string
  text: string
}

export interface PickedLine {
  sign: ' ' | '+' | '-'
  text: string
  old?: number
  new?: number
}

/** A comment being written: the lines it is on, and what is typed so far. It stays while the view is elsewhere. */
export interface Writing {
  path: string
  from: number
  to: number
  text: string
}
export const useWriting = scopedStore<Record<string, Writing | undefined>>(() => ({}))
export const setWriting = (session: string, writing: Writing | undefined) => useWriting.setState({ [session]: writing })

const QUOTE_MAX = 8000

export const useCommentStore = kept<readonly Comment[]>('comments', { words: true, session: bySession })
const NONE: readonly Comment[] = []
export const useComments = (session: string) => useCommentStore((s) => s[session] ?? NONE)
export const useCommentCount = (session: string) => useCommentStore((s) => s[session]?.length ?? 0)

export function rangeLabel(lines: readonly PickedLine[]): string {
  const numbers = (lines.some((line) => line.new !== undefined) ? lines.map((line) => line.new) : lines.map((line) => line.old)).filter((n) => n !== undefined)
  if (numbers.length === 0) return 'lines'
  const first = numbers[0]!
  const last = numbers[numbers.length - 1]!
  const removed = lines.every((line) => line.sign === '-') ? 'removed ' : ''
  return first === last ? `${removed}line ${first}` : `${removed}lines ${first}-${last}`
}

export function quoteOf(lines: readonly PickedLine[]): string {
  const kept: string[] = []
  let size = 0
  for (const line of lines) {
    const row = line.sign + line.text
    if (size + row.length + 1 > QUOTE_MAX && kept.length > 0) break
    kept.push(row)
    size += row.length + 1
  }
  const left = lines.length - kept.length
  if (left > 0) kept.push(`… ${left} more ${left === 1 ? 'line' : 'lines'}`)
  return kept.join('\n')
}

const put = (session: string, comments: readonly Comment[]) => useCommentStore.put(session, comments.length ? comments : undefined)
export const commentsOf = (session: string) => useCommentStore.getState()[session] ?? NONE

function commentOf(path: string, lines: readonly PickedLine[], text: string, place?: string): Comment | undefined {
  const comment = text.replace(/\r\n?/g, '\n').trim()
  if (!comment || lines.length === 0) return undefined
  const range = place ? `${rangeLabel(lines)} ${place}` : rangeLabel(lines)
  return { id: crypto.randomUUID(), path, range, quote: quoteOf(lines), text: comment }
}
export function addComment(session: string, path: string, lines: readonly PickedLine[], text: string, place?: string) {
  const one = commentOf(path, lines, text, place)
  if (one) put(session, [...commentsOf(session), one])
}
/** The comment as the words it sends, for a message box with no chips: a bot's. Empty when there is nothing to say. */
export const commentText = (path: string, lines: readonly PickedLine[], text: string, place?: string) => {
  const one = commentOf(path, lines, text, place)
  return one ? block(one) : ''
}
export const removeComments = (session: string, gone: readonly string[]) => put(session, commentsOf(session).filter(({ id }) => !gone.includes(id)))

const block = ({ path, range, quote, text }: Comment) => {
  const longest = Math.max(0, ...quote.split(/[^`]+/).map((run) => run.length))
  const fence = '`'.repeat(Math.max(3, longest + 1))
  return `In \`${path}\`, ${range}:\n\n${fence}diff\n${quote}\n${fence}\n\n${text}`
}

/** The message to send: the comments, then `text`. */
export const promptText = (comments: readonly Comment[], text: string) =>
  comments.length === 0 ? text : [...comments.map(block), ...(text.trim() ? [text.trim()] : [])].join('\n\n')

import { useQuery } from '@tanstack/react-query'
import type { Picture, Row } from '@/models/sessions'
import { readEnd } from '@/models/sessions'
import { type TurnMade, madeBy } from './made'
import { type WrittenPage, writtenPage } from '@/lib/writtenPage'
import { fileOf } from './toolFile'

// What the last turn of a session came to, for a card that stands for it (features/inbox).

/** One change to a file, as its call wrote it. */
export interface Edit {
  path: string
  input: Record<string, unknown>
}
export interface Outcome extends TurnMade {
  /** The agent's last message, whole. */
  answer: string
  /** Its first words that say something, or the question it ends with, without the marks of its text. */
  says: string
  /** It ends with a question to the person. */
  asks: boolean
  edits: readonly Edit[]
  /** The last picture that a tool gave back, such as a screenshot. */
  picture?: Picture
}

const MOST = 140

/** The words of a piece of Markdown on one line, without code blocks, headings and tables. */
const plain = (text: string) =>
  text
    .replace(/```[\s\S]*?(```|$)/g, '\n')
    .split('\n')
    .filter((line) => !/^\s*(#|\||[-*_]{3,}\s*$)/.test(line))
    .map((line) => line.replace(/^\s*(?:[-*+]|\d+[.)]|>)\s+/, ''))
    .join('\n')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/(\*\*|__|`|~~)/g, '')
    .replace(/(^|\s)[*_](\S[^*_\n]*)[*_]/g, '$1$2')

/** Words like "Done." say nothing, so the sentence after them comes along. */
const SHORT = 24

/** The first sentence that says something, and no more than fits under a card. */
export function firstWords(text: string): string {
  const paragraph = plain(text).split('\n').map((line) => line.trim()).filter(Boolean)
  const sentences = (paragraph.length > 1 && paragraph[0]!.length < SHORT ? `${paragraph[0]} ${paragraph[1]}` : (paragraph[0] ?? '')).split(/(?<=[.!?])\s+(?=\S)/)
  let words = sentences[0] ?? ''
  for (let at = 1; at < sentences.length && words.length < SHORT; at++) words += ` ${sentences[at]}`
  words = words.replace(/:$/, '.')
  return words.length > MOST ? `${words.slice(0, words.lastIndexOf(' ', MOST)).replace(/[,;:]$/, '')}…` : words
}

/** The question that it ends with. */
export const lastQuestion = (text: string) => firstWords(plain(text).trim().split('\n').at(-1)!.split(/(?<=[.!?])\s+(?=\S)/).at(-1)!)

/** Whether its last line asks the person something. */
export const endsWithQuestion = (text: string) => /\?["'”’)*_\s]*$/.test(plain(text).trim())

export function outcomeOf(rows: readonly Row[]): Outcome {
  const end = rows.findLast((row) => row.kind === 'end')
  const from = rows.findLastIndex((row) => row.kind === 'user') + 1
  const turn = rows.slice(from)
  const answer = turn.findLast((row) => row.kind === 'text')?.text ?? ''
  const asks = endsWithQuestion(answer)
  const edits: Edit[] = []
  // Also those of the page tools: in the session each has a card of its own there.
  const pages = new Map<string, WrittenPage>()
  let picture: Picture | undefined
  const look = (row: Row) => {
    if (row.kind !== 'tool') return
    row.children.forEach(look)
    if (row.state !== 'done') return
    picture = row.images?.findLast((one) => one.data && one.type.startsWith('image/')) ?? picture
    const page = writtenPage(row)
    if (page) {
      pages.delete(page.id)
      pages.set(page.id, { id: page.id, title: page.title })
    }
    const path = row.name === 'Read' ? undefined : fileOf(row.name, row.input)?.path
    if (path) edits.push({ path, input: row.input })
  }
  turn.forEach(look)
  return { ...(madeBy(rows, end?.key ?? '') ?? { files: [] }), pages: [...pages.values()], answer, says: asks ? lastQuestion(answer) : firstWords(answer), asks, edits, picture }
}

/** `at`: when the session last moved. It is read once for each time. */
export const useOutcome = (session: string, at: number) => useQuery({ queryKey: ['outcome', session, at], queryFn: () => readEnd(session).then(outcomeOf), staleTime: Infinity, gcTime: 30 * 60_000 })

import { HUES, type Hue, type Note, pointsOf } from '@shared/pdfNotes'
import { type Info, citation, pagesCited, shortTitle } from './citation'
import type { Labels } from './labels'
import type { Entry } from './outline'

// The notes as a list reads them and as Markdown writes them: by chapter, in page order (nexus #2837).

/** The names of the colours, as a marker's. */
export const HUE_NAMES: Record<Hue, string> = { apricot: 'Orange', ice: 'Blue', mint: 'Green', iris: 'Purple', orchid: 'Pink' }

export const pageOf = ({ kind }: Note): number | undefined => (kind.kind === 'desk' ? undefined : kind.kind === 'ink' ? kind.page : kind.at.page)
/** Its place on its page: a card's corner, a passage's first line, a drawing's corner. */
export function pointOf({ kind }: Note): { page: number; x: number; y: number } | undefined {
  if (kind.kind === 'desk') return
  if (kind.kind !== 'ink') return kind.at
  const [x, y] = kind.ink.strokes.flat().reduce(([left, top], [x, y]) => [Math.min(left, x), Math.min(top, y)] as const, [Infinity, Infinity] as const)
  return { page: kind.page, x, y }
}
/** By page, down it, and across; those of no page last. */
export function inPageOrder(notes: readonly Note[]): Note[] {
  const place = new Map(notes.map((note) => [note, pointOf(note) ?? { page: Infinity, x: 0, y: 0 }]))
  const by = (a: number, b: number) => (a === b ? 0 : a - b)
  return [...notes].sort((a, b) => {
    const [one, other] = [place.get(a)!, place.get(b)!]
    return by(one.page, other.page) || one.y - other.y || one.x - other.x || a.created - b.created || (a.id < b.id ? -1 : 1)
  })
}

export interface Words {
  quote?: string
  words?: string
  /** Ink and nothing else. */
  drawing: boolean
}
export function wordsOf(note: Note): Words {
  const quote = (note.kind.kind === 'passage' && note.kind.text.trim()) || undefined
  const words = note.card?.text.trim() || undefined
  return { quote, words, drawing: !quote && !words && pointsOf(note) > 0 }
}
/** One line for a row or a flag. */
export function lineOf(note: Note): { text: string; quoted: boolean } {
  const { quote, words, drawing } = wordsOf(note)
  return { text: (words ?? quote ?? (drawing ? 'Drawing' : 'Empty note')).split(/\s+/).join(' '), quoted: !words && !!quote }
}

export interface Group {
  title: string
  notes: Note[]
}
export const UNPINNED = 'Not on a page'
/** `notes` in page order, under the first level of the table of contents. */
export function grouped(notes: readonly Note[], outline: readonly Entry[]): Group[] {
  const chapters = outline.flatMap(({ depth, title, to }) => (depth || !to ? [] : [{ title, page: to.page }])).sort((a, b) => a.page - b.page)
  const groups: (Group & { chapter: number })[] = []
  const loose = notes.filter((note) => note.kind.kind === 'desk')
  for (const note of notes) {
    const page = pageOf(note)
    if (page === undefined) continue
    const chapter = chapters.findLastIndex((one) => one.page <= page)
    if (groups.at(-1)?.chapter !== chapter) groups.push({ chapter, title: chapters[chapter]?.title ?? 'Notes', notes: [] })
    groups.at(-1)!.notes.push(note)
  }
  return [...groups.map(({ title, notes }) => ({ title, notes })), ...(loose.length ? [{ title: UNPINNED, notes: loose }] : [])]
}

export interface Filter {
  words: string
  hues: readonly Hue[]
}
export function kept(note: Note, { words, hues }: Filter): boolean {
  if (hues.length && !hues.includes(note.hue)) return false
  const wanted = words.trim().toLowerCase()
  const said = wordsOf(note)
  return !wanted || [said.quote, said.words].some((text) => text?.toLowerCase().includes(wanted))
}
export const huesIn = (notes: readonly Note[]) => HUES.filter((hue) => notes.some((note) => note.hue === hue))

/** A line that would start a heading or a quote is kept as it reads. */
const plain = (text: string) => text.split('\n').map((line) => (/^\s*[#>]/.test(line) ? `\\${line.trimStart()}` : line.trimEnd())).join('\n')
const quoted = (text: string) => text.split('\n').map((line) => `> ${line.trimEnd()}`.trimEnd()).join('\n')

export function markdown(groups: readonly Group[], { info, path, labels }: { info: Info; path: string; labels: Labels }): string {
  const blocks = [`# Notes on ${shortTitle(info, path)}`]
  if (!groups.length) blocks.push('No notes.')
  for (const { title, notes } of groups) {
    blocks.push(`## ${title}`)
    for (const [n, note] of notes.entries()) {
      if (n) blocks.push('---')
      const { quote, words, drawing } = wordsOf(note)
      const page = pageOf(note)
      if (drawing) {
        blocks.push(`(drawing)${page ? ` ${pagesCited(labels, page, page)}` : ''}`)
        continue
      }
      if (quote) blocks.push(quoted(quote))
      if (words) blocks.push(plain(words))
      if (!quote && !words) blocks.push('(empty note)')
      if (page) blocks.push(`— ${citation(info, path, labels, page, page)}`)
    }
  }
  return `${blocks.join('\n\n')}\n`
}

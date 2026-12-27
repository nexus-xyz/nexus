import { distance, DocText } from './anchor'
import { type Labels } from './labels'
import { fold } from './pageIndex'

// An answer cites a PDF as [p.N: "exact words"], N the printed page. Each is looked up before it is shown as checked,
// and never moved to another page: a citation that is one page off stays unchecked. The rules and the numbers are
// the GPUI app's (nexus #2915, pdf_citation_check.rs).

/** How much of a quote's words must be alike, over the whole of it. */
const NEAR = 0.8
/** With fewer words of three letters or more it is no prose, and must be there as it is. */
const PROSE = 4
/** A few letters are on every page. */
const SHORTEST = 12
const MOST_RANGE = 10
const MOST_QUOTE = 2_000

/** `verified`: the words are on that page. `look`: only the page can tell. `absent`: they are not there. */
export type Found = { state: 'verified'; page: number } | { state: 'look'; page: number } | { state: 'absent' }
export interface Cited {
  /** The letters of the answer that it takes. */
  from: number
  to: number
  /** As the answer has it: "25", "iv", "12-13". */
  label: string
  quote: string
}
export type Checked = Cited & { found: Found }

const QUOTE = `["'“”‘’]`
const START = /\[pp?\.\s*([\p{L}\p{N}–—-]+)\s*[:,]\s*["'“”‘’]/giu
const END = new RegExp(`${QUOTE}\\s*\\]`, 'gu')

export function citations(answer: string): Cited[] {
  const found: Cited[] = []
  START.lastIndex = 0
  for (let start = START.exec(answer); start; start = START.exec(answer)) {
    END.lastIndex = START.lastIndex
    const end = END.exec(answer)
    // The first quotation mark that a bracket closes. One further away is of something else.
    if (!end || end.index - START.lastIndex > MOST_QUOTE) {
      START.lastIndex = start.index + 1
      continue
    }
    found.push({ from: start.index, to: END.lastIndex, label: start[1]!, quote: answer.slice(START.lastIndex, end.index) })
    START.lastIndex = END.lastIndex
  }
  return found
}

const SCRIPTS = Object.fromEntries([...'₀₁₂₃₄₅₆₇₈₉ₐₑₒₓₖₗₘₙₚₛₜᵢⱼ₊₋⁰¹²³⁴⁵⁶⁷⁸⁹ᴷᵀ⁺⁻'].map((from, n) => [from, [...'0123456789aeoxklmnpstij+-0123456789KT+-'][n]!]))
/** As a quote and a page are compared: without LaTeX and an editor's brackets, folded, a word broken at a line's end whole, and one space for anything but letters and digits. */
export const normalise = (text: string) =>
  fold(
    [...text.replaceAll('\u00ad', '')]
      .map((letter) => SCRIPTS[letter] ?? letter)
      .join('')
      .replace(/\\[()[\]]|\\[a-z]+|[_^{}]/gi, ' ')
      .replace(/\[[a-z]{1,3}\]/g, ''),
  )
    .replace(/(?<=\p{L})[-–—]\s+(?=\p{Ll})/gu, '')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()

const has = (text: string, words: string) => ` ${text} `.includes(` ${words} `)
/** The whole span is measured: a long quote is looked for by its ends, and what is between may be made up. */
function near(text: string, words: string): boolean {
  const doc = new DocText([{ text, lead: { kind: 'new' } }])
  const at = doc.locate({ quote: { exact: words, prefix: '', suffix: '' }, position: { page: 1, start: 0 } })
  return !!at && 1 - distance(words, text.slice(at.start[1], at.end[1])) / words.length >= NEAR
}
const prose = (words: string) => words.split(' ').filter((word) => /^[a-z]{3,}$/.test(word)).length >= PROSE

/** `text`: a page's words, from 1. */
export function checkCitations(answer: string, pages: number, text: (page: number) => string, labels: Labels): Checked[] {
  const read = new Map<number, string>()
  const on = (page: number) => {
    let words = read.get(page)
    if (words === undefined) read.set(page, (words = normalise(text(page))))
    return words
  }
  /** A printed number is never taken for one of the file's: without labels they are the same. */
  const pageOf = (label: string): number | undefined => {
    if (!labels) return /^\d+$/.test(label) && Number(label) >= 1 && Number(label) <= pages ? Number(label) : undefined
    const at = labels.indexOf(label)
    const like = at < 0 ? labels.findIndex((one) => one.toLowerCase() === label.toLowerCase()) : at
    return like < 0 ? undefined : like + 1
  }
  const named = (label: string): number[] => {
    const page = pageOf(label)
    if (page) return [page]
    const [, a, b] = /^(.+?)[-–—](.+)$/.exec(label) ?? []
    const [from, to] = [a && pageOf(a), b && pageOf(b)]
    return from && to && from <= to && to - from < MOST_RANGE ? Array.from({ length: to - from + 1 }, (_, n) => from + n) : []
  }
  const judge = ({ label, quote }: Cited): Found => {
    const cited = named(label)
    const words = normalise(quote)
    if (!cited.length || !words) return { state: 'absent' }
    const look: Found = { state: 'look', page: cited[0]! }
    const isProse = prose(words)
    if (!isProse && words.length < SHORTEST) return look
    const holds = (page: number) => has(on(page), words) || (isProse && near(on(page), words))
    const page = cited.find(holds)
    if (page) return { state: 'verified', page }
    // On the page before or after, on the file's page of that number, or over a page's end.
    const beside = cited.flatMap((one) => [one - 1, one + 1]).concat(labels && /^\d+$/.test(label) ? Number(label) : [])
    if (beside.some((one) => one >= 1 && one <= pages && !cited.includes(one) && holds(one))) return look
    if (cited.some((one) => [[one - 1, one], [one, one + 1]].some(([a, b]) => a! >= 1 && b! <= pages && has(`${on(a!)} ${on(b!)}`, words)))) return look
    return !isProse || cited.every((one) => !on(one)) ? look : { state: 'absent' }
  }
  return citations(answer).map((one) => ({ ...one, found: judge(one) }))
}

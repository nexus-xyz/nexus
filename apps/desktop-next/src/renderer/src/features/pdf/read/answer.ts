import type { Checked } from './cite'

// An answer as it is drawn once its quotes were looked up. What the agent wrote stays as it is: this makes the text that
// Markdown draws. A mark is a link to a name that only this window knows, so that no link of the agent passes for one.

export interface Drawn {
  text: string
  /** By the link's address. */
  marks: ReadonlyMap<string, Checked>
  /** Some of it is the agent's own words, with a bar at their side. */
  own: boolean
}

const escaped = (words: string) => words.replace(/\s+/g, ' ').replace(/[\\`*_[\]<>$~|&]/g, '\\$&')

/** Paragraphs, from their first letter to their last. A fenced block is one. */
function blocks(text: string): [number, number][] {
  const all: [number, number][] = []
  let from: number | undefined
  let [at, end] = [0, 0]
  let fence: string | undefined
  for (const line of text.split('\n')) {
    const mark = /^\s*(```|~~~)/.exec(line)?.[1]
    if (mark && (!fence || fence === mark)) fence = fence ? undefined : mark
    if (line.trim() || fence) {
      from ??= at
      end = at + line.length
    } else if (from !== undefined) {
      all.push([from, end])
      from = undefined
    }
    at += line.length + 1
  }
  if (from !== undefined) all.push([from, end])
  return all
}
const isProse = (text: string) => !/^\s*([#|>]|```|~~~)/.test(text) && /\p{L}/u.test(text)

/** `secret`: what the links are called by. A quote in code is code. */
export function drawAnswer(answer: string, checked: readonly Checked[], secret: string): Drawn {
  const marks = new Map<string, Checked>()
  const parts = blocks(answer).reduce<[number, number][]>((all, [from, to]) => {
    // A quote that runs over an empty line keeps its paragraphs together.
    const before = all.at(-1)
    if (before && checked.some((one) => one.from < before[1] && one.to > before[1])) before[1] = to
    else all.push([from, to])
    return all
  }, [])
  let own = false
  let [text, at] = ['', 0]
  for (const [from, to] of parts) {
    text += answer.slice(at, from)
    at = to
    const said = answer.slice(from, to)
    if (/^\s*(```|~~~)/.test(said)) {
      text += said
      continue
    }
    const inside = checked.filter((one) => one.from >= from && one.to <= to)
    let [drawn, on] = ['', from]
    for (const one of inside) {
      const href = `#${secret}-${marks.size}`
      marks.set(href, one)
      drawn += `${answer.slice(on, one.from)}[${escaped(`“${one.quote}” (p. ${one.label})`)}](${href})`
      on = one.to
    }
    drawn += answer.slice(on, to)
    // A paragraph with nothing in it that was checked is the agent's own.
    const mine = isProse(said) && !inside.some(({ found }) => found.state === 'verified')
    own ||= mine
    text += mine ? drawn.split('\n').map((line) => `> ${line}`).join('\n') : drawn
  }
  return { text: text + answer.slice(at), marks, own }
}

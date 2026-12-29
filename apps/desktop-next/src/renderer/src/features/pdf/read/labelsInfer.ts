import type { Glyph } from './glyphs'
import type { Labels } from './labels'
import { lineBoxes, lines, textBetween } from './text'

const EDGE = 0.1
const FRONT = 12
const SPREAD = 12
const MIN_PAGES = 4
const AGREE = 0.6
const MIN_ROMAN = 2
const MOST_PAGES = 100_000

export type Printed = { kind: 'arabic'; value: number } | { kind: 'roman'; value: number; lower: boolean }
export type Sampled = readonly [page: number, numbers: readonly Printed[]]

const numerals = [
  [1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'],
  [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']
] as const

export function roman(value: number): string {
  let result = ''
  for (const [amount, letters] of numerals) {
    while (value >= amount) {
      result += letters
      value -= amount
    }
  }
  return result
}

function parse(word: string): Printed | undefined {
  word = word.replace(/^[.,:;()[\]|]+|[.,:;()[\]|]+$/g, '')
  if (/^[0-9]{1,4}$/.test(word)) return { kind: 'arabic', value: Number(word) }
  if (!/^[ivxlcdm]{1,7}$/i.test(word)) return
  const upper = word.toUpperCase()
  let value = 0
  let start = 0
  for (const [amount, letters] of numerals) {
    while (upper.startsWith(letters, start)) {
      value += amount
      start += letters.length
    }
  }
  if (roman(value) === upper) return { kind: 'roman', value, lower: word[0] !== upper[0] }
}

export function printedOn(glyphs: readonly Glyph[], height: number): Printed[] {
  const numbers: Printed[] = []
  for (const [a, b] of lines(glyphs)) {
    const box = lineBoxes(glyphs, a, b)[0]
    if (!box) continue
    const middle = (box[1] + box[3]) / 2
    if (middle > height * EDGE && middle < height * (1 - EDGE)) continue
    const words = textBetween(glyphs, a, b).split(/\s+/).filter((word) => /[\p{L}\p{N}]/u.test(word))
    for (const word of words.length > 1 ? [words[0]!, words.at(-1)!] : words) {
      const number = parse(word)
      if (number) numbers.push(number)
    }
  }
  return numbers
}

export function sample(count: number): number[] {
  const pages = new Set(Array.from({ length: Math.min(count, FRONT) }, (_, i) => i + 1))
  if (count > FRONT) {
    for (let k = 0; k < SPREAD; k++) pages.add(1 + Math.floor(k * (count - 1) / (SPREAD - 1)))
  }
  return [...pages]
}

// Every front page with a Roman numeral must allow the same offset and case.
function romanFront(labels: string[], sampled: readonly Sampled[], first: number): void {
  let common: Map<string, { offset: number; lower: boolean }> | undefined
  const pages: number[] = []
  for (const [page, numbers] of sampled) {
    if (page >= first) break
    const choices = new Map<string, { offset: number; lower: boolean }>()
    for (const number of numbers) {
      if (number.kind !== 'roman') continue
      const offset = page - number.value
      choices.set(`${offset}:${number.lower}`, { offset, lower: number.lower })
    }
    if (!choices.size) continue
    pages.push(page)
    common ??= choices
    for (const key of common.keys()) if (!choices.has(key)) common.delete(key)
  }
  if (pages.length < MIN_ROMAN || common?.size !== 1) return
  const { offset, lower } = [...common.values()][0]!
  for (let page = pages[0]!; page <= pages.at(-1)!; page++) {
    const label = roman(page - offset)
    labels[page - 1] = lower ? label.toLowerCase() : label
  }
}

export function labelsFrom(count: number, sampled: readonly Sampled[]): string[] | undefined {
  const votes = new Map<number, number>()
  const numbered: [number, Set<number>][] = []
  for (const [page, numbers] of sampled) {
    const offsets = new Set<number>()
    for (const number of numbers) {
      if (number.kind === 'arabic' && number.value > 0) offsets.add(page - number.value)
    }
    if (!offsets.size) continue
    numbered.push([page, offsets])
    for (const offset of offsets) votes.set(offset, (votes.get(offset) ?? 0) + 1)
  }
  let offset = 0
  let support = 0
  for (const [candidate, n] of votes) {
    if (n > support) {
      offset = candidate
      support = n
    }
  }
  if (offset === 0 || support < MIN_PAGES || support / numbered.length < AGREE) return
  for (const [candidate, n] of votes) if (candidate !== offset && n * 2 >= support) return

  // A different sequence can bound the range. Inside it, a contradiction rules the whole sequence out.
  let first = Math.max(offset, 0) + 1
  let last = count
  let seen = 0
  for (const [page, offsets] of numbered) {
    if (offsets.has(offset)) seen++
    else if (!seen) first = Math.max(first, page + 1)
    else if (seen === support) {
      last = page - 1
      break
    } else return
  }
  const labels = Array<string>(count).fill('')
  for (let page = first; page <= last; page++) labels[page - 1] = String(page - offset)
  romanFront(labels, sampled, first)
  return labels
}

export async function inferLabels(count: number, read: (page: number) => Promise<{ glyphs: readonly Glyph[]; height: number }>): Promise<Labels> {
  if (count < MIN_PAGES || count > MOST_PAGES) return
  const sampled: Sampled[] = []
  for (const page of sample(count)) {
    const text = await read(page).catch(() => undefined)
    if (text) sampled.push([page, printedOn(text.glyphs, text.height)])
  }
  return labelsFrom(count, sampled)
}

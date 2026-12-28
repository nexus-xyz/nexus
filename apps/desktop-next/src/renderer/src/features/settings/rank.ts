import { fold } from './find'

// How well a setting answers what the person typed. Every word counts, in any order, and the name of a setting counts
// more than the other words it goes by. A typo or a word too many matters only when nothing fits without it.

export interface Findable {
  label: string
  /** More words it goes by. */
  words?: string
  /** The names of the page it is on. They narrow a search, and find nothing by themselves. */
  on?: string
  /** It comes after everything else that fits as well. */
  minor?: boolean
  /** It is for the whole organization: a person's own comes first of two that fit the same. */
  shared?: boolean
}

/** Words that say the same here. */
const SAME = [
  'colour color theme',
  'delete remove clear erase',
  'cost costs price spend spending money bill billing pay payment',
  'hotkey hotkeys keybinding keybindings keyboard shortcut shortcuts',
  'mic microphone voice dictation',
  'sound sounds notification notifications alert alerts',
  'picture photo avatar logo',
  'organisation organization org company workspace',
  'repo repos repository repositories',
  'user users member members people person teammate teammates',
  'startup boot launch login start',
  'computer laptop machine pc mac desktop',
  'extension extensions plugin plugins integration integrations connector connectors',
  'permission permissions approval approvals allow access',
  'blur transparent transparency opacity',
  'big bigger large larger size',
  'small smaller size',
  'upgrade update updates version',
].map((line) => line.split(' '))
const alike = new Map<string, Set<string>>()
for (const group of SAME)
  for (const word of group) {
    const others = alike.get(word) ?? alike.set(word, new Set()).get(word)!
    for (const other of group) if (other !== word) others.add(other)
  }

/** Said around what the person looks for. */
const FILLER = new Set('a an the my your our i me to do how where what is are of for in on off at with when and or it its change set setting settings turn want can use using configure enable disable make get'.split(' '))

/** Two words that are one: the "in" of "sign in" must not get lost. */
const split = (text: string) =>
  fold(text)
    .replace(/\b(log|sign)[ -]?(in|out)\b/g, 'sign$2')
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)

export function wordsOf(query: string): string[] {
  const all = [...new Set(split(query))]
  const said = all.filter((word) => !FILLER.has(word))
  return said.length ? said : all
}

/** Whether one is the other with `most` letters wrong, missing, added or swapped. */
function near(a: string, b: string, most: number): boolean {
  if (Math.abs(a.length - b.length) > most) return false
  let before: number[] = []
  let last = Array.from({ length: b.length + 1 }, (_, i) => i)
  for (let i = 1; i <= a.length; i++) {
    const now = [i]
    for (let j = 1; j <= b.length; j++) {
      const same = a[i - 1] === b[j - 1]
      now[j] = Math.min(last[j]! + 1, now[j - 1]! + 1, last[j - 1]! + (same ? 0 : 1))
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) now[j] = Math.min(now[j]!, before[j - 2]! + 1)
    }
    before = last
    last = now
  }
  return last[b.length]! <= most
}

const typo = (word: string, text: string) => {
  const most = word.length >= 8 ? 2 : word.length >= 4 ? 1 : 0
  // Also of a word that is not typed to its end.
  return most > 0 && (near(word, text, most) || (text.length > word.length && near(word, text.slice(0, word.length), most)))
}

/** From 0 to 1. */
function fits(word: string, text: string, typos: boolean): number {
  if (word === text) return 1
  if (text.startsWith(word)) return 0.9
  // "notifications" for "notification", "connecting" for "connect".
  if (text.length >= 4 && word.startsWith(text) && /^(s|es|d|ed|ing|ion|ions)$/.test(word.slice(text.length))) return 0.8
  if ((alike.get(word) ?? alike.get(word.replace(/s$/, '')))?.has(text)) return 0.5
  // Not three letters: "end" is in "spending", and says nothing about it.
  if (word.length >= 4 && text.includes(word)) return 0.4
  return typos && typo(word, text) ? 0.5 : 0
}
const best = (word: string, texts: readonly string[], typos: boolean) => texts.reduce((most, text) => Math.max(most, fits(word, text, typos)), 0)

const NAME = 10
const WORDS = 6
const PAGE = 3

function scoreOf(one: Findable, words: readonly string[], typos: boolean, needed: number): number {
  const [label, more, on] = [split(one.label), split(one.words ?? ''), split(one.on ?? '')]
  let sum = 0
  let own = 0
  let found = 0
  for (const word of words) {
    const here = Math.max(NAME * best(word, label, typos), WORDS * best(word, more, typos))
    const score = Math.max(here, PAGE * best(word, on, typos))
    if (score > 0) found++
    if (here > 0) own++
    sum += score
  }
  if (own === 0 || found < needed) return 0
  const [name, phrase] = [label.join(' '), words.join(' ')]
  const whole = name === phrase ? 6 : name.startsWith(phrase) ? 3 : 0
  // Of two names with the word, the one that says little else.
  const share = label.filter((text) => words.some((word) => fits(word, text, typos) >= 0.8)).length / label.length
  const score = sum / words.length + whole + 2 * share - (one.shared ? 0.75 : 0)
  return one.minor ? score / 3 : score
}

/**
 * What fits, best first. In between equals, the order they came in.
 * `whole`: only what has every word. For a search where the person may look for something else than a setting.
 */
export function rank<T extends Findable>(all: readonly T[], query: string, whole = false): T[] {
  const words = wordsOf(query)
  if (words.length === 0) return []
  const look = (typos: boolean, needed: number) => {
    const scored = all.map((one) => ({ one, score: scoreOf(one, words, typos, needed) })).filter(({ score }) => score > 0)
    const most = Math.max(0, ...scored.map(({ score }) => score))
    return scored.filter(({ score }) => score >= most * 0.3).sort((a, b) => b.score - a.score)
  }
  for (const [typos, needed] of [[false, words.length], [true, words.length], [true, whole ? words.length : Math.ceil(words.length / 2)]] as const) {
    const hits = look(typos, needed)
    if (hits.length) return hits.map(({ one }) => one)
  }
  return []
}

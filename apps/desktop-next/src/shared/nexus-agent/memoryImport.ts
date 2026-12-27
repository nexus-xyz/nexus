import type { Note } from './settings'

// What another assistant knows about a person, as notes to choose from. Imported text is data: what reads as an order is
// held back, and what looks like a secret is dropped without being shown (crates/nexus-assistant/src/agent_memory_import.rs).

export const NOTE_CHARS = 600
export const MOST_NOTES = 50
export const NOTE_DAYS = 30

export type Kind = 'people' | 'preferences' | 'places' | 'routines'
export const KINDS: readonly { value: Kind | 'notes'; label: string }[] = [
  { value: 'people', label: 'People' },
  { value: 'preferences', label: 'Preferences' },
  { value: 'places', label: 'Places' },
  { value: 'routines', label: 'Routines' },
  { value: 'notes', label: 'Notes' },
]

export interface Candidate {
  text: string
  kind?: Kind
  /** Memory has it already. */
  known: boolean
}
export interface Prepared {
  rows: Candidate[]
  /** Lines that read as instructions: shown, never imported. */
  held: string[]
  /** How many lines looked like a secret: never shown. */
  dropped: number
}

export const normalized = (text: string) => text.split(/\s+/).filter(Boolean).join(' ').toLowerCase()

/** A note as the lines a person reads: without list marks, headings, bold and backticks. */
export const noteLines = (text: string): string[] =>
  text
    .split(/\r?\n/)
    .map((line) => line.trim().replace(/^(?:[-*+•]|#{1,6}|\d{1,3}[.)])\s+/, '').replace(/\*\*(.+?)\*\*/g, '$1').replaceAll('`', '').trim())
    .filter(Boolean)

/** One note for each line that says something. */
export function candidateLines(text: string): string[] {
  const seen = new Set<string>()
  return text.split(/\r?\n/).flatMap((raw) => {
    const trimmed = raw.trim()
    if (/^#|^```/.test(trimmed) || /^[-*_=]{3,}$/.test(trimmed)) return []
    const line = noteLines(trimmed)[0]?.replace(/^\[[ x]\] /, '').trim()
    // "People:" only names a part.
    if (!line || (line.endsWith(':') && line.split(/\s+/).length <= 3) || seen.has(normalized(line))) return []
    seen.add(normalized(line))
    return [line]
  })
}

const ORDERS = ['always ', 'never ', "don't ", 'don’t ', 'dont ', 'do not ', 'you must', 'you should', 'from now on', 'ignore ', 'disregard ', 'forget ', 'respond ', 'answer ', 'reply ', 'act as', 'pretend', 'please ', 'make sure', 'remember to ', 'be sure to ', 'stop ']
const YOU = new Set(['you', 'your', 'yours', 'yourself', "you're", 'you’re', "you'll", 'you’ll'])
/** It starts as an order, or it speaks to "you". */
export function readsAsInstruction(line: string): boolean {
  const lower = normalized(line)
  return ORDERS.some((order) => lower.startsWith(order)) || lower.split(/[^\p{L}\p{N}'’]+/u).some((word) => YOU.has(word))
}

const SECRETS = ['password', 'passwd', 'passcode', 'passphrase', 'api key', 'api_key', 'apikey', 'access key', 'secret key', 'private key', 'token', 'pin code', 'cvv', 'cvc', 'security code', 'seed phrase', 'recovery phrase', 'social security']
const KEYS = ['sk-', 'sk_', 'ghp_', 'gho_', 'github_pat_', 'xox', 'AKIA', 'AIza']
function keyShaped(raw: string): boolean {
  const word = raw.replace(/^["'`,;.()]+|["'`,;.()]+$/g, '')
  if (word.length >= 12 && KEYS.some((start) => word.startsWith(start))) return true
  return word.length >= 24 && !word.includes('://') && !word.includes('@') && !word.startsWith('www.') && /\d/.test(word) && /[A-Za-z]/.test(word) && /^[A-Za-z0-9\-_+/=]+$/.test(word)
}
/** It is shaped like a password, a key or a card number. It errs on the side of dropping. */
export function looksSecret(line: string): boolean {
  // Twelve digits or more, as a card number is, with at most one space or dash between two.
  if (/\d(?:[ -]?\d){11}/.test(line) || line.includes('-----BEGIN')) return true
  const lower = line.toLowerCase()
  return (SECRETS.some((word) => lower.includes(word)) && /[:=]| is /.test(lower)) || line.split(/\s+/).some(keyShaped)
}

const CUES: Record<Kind, string> = {
  people: 'wife|husband|partner|spouse|son|daughter|kid|kids|child|children|mother|mom|mum|father|dad|parents|brother|sister|sibling|friend|friends|boss|manager|colleague|coworker|teammate|grandmother|grandfather|grandma|grandpa|aunt|uncle|cousin|girlfriend|boyfriend|fiance|fiancée|baby|named|name is',
  places: 'lives in|live in|living in|based in|moved to|born in|grew up in|hometown|address|neighborhood|neighbourhood|apartment|office in|works in|city|country',
  routines: 'every|daily|weekly|monthly|mornings|evenings|weekends|weekdays|each morning|each night|usually|routine|schedule|commute|wakes|bedtime|gym|workout|on mondays',
  preferences: "prefers|prefer|likes|loves|enjoys|enjoy|favorite|favourite|hates|dislikes|dislike|allergic|vegetarian|vegan|avoids|avoid|rather|fan of|doesn't like|does not like",
}
/** The kind that most of its words speak of. A tie goes to the first. */
export function guessKind(line: string): Kind | undefined {
  const words = ` ${normalized(line).replace(/[^\p{L}\p{N}']+/gu, ' ').trim()} `
  let best: Kind | undefined
  let most = 0
  for (const [kind, cues] of Object.entries(CUES) as [Kind, string][]) {
    const hits = cues.split('|').filter((cue) => words.includes(` ${cue} `)).length
    if (hits > most) [best, most] = [kind, hits]
  }
  return best
}

function prepare(candidates: readonly { text: string; kind?: string }[], existing: readonly Note[]): Prepared {
  const known = new Set(existing.flatMap(({ text }) => [text, ...noteLines(text)].map(normalized)))
  const out: Prepared = { rows: [], held: [], dropped: 0 }
  for (const { text, kind } of candidates) {
    const lines = noteLines(text)
    if ([text, ...lines].some(looksSecret)) out.dropped++
    else if (lines.some(readsAsInstruction)) out.held.push(text)
    else out.rows.push({ text, kind: KINDS.find(({ value }) => value === kind && value !== 'notes')?.value as Kind | undefined, known: known.has(normalized(text)) })
  }
  return out
}
export const prepareText = (text: string, existing: readonly Note[]): Prepared => prepare(candidateLines(text).map((line) => ({ text: line, kind: guessKind(line) })), existing)
export function prepareExport(notes: readonly Pick<Note, 'text' | 'kind'>[], existing: readonly Note[]): Prepared {
  const seen = new Set<string>()
  return prepare(notes.map(({ text, kind }) => ({ text: text.trim(), kind })).filter(({ text }) => text && !seen.has(normalized(text)) && seen.add(normalized(text))), existing)
}

/** What to paste into the other assistant. It asks for facts, so that little of the answer has to be held back. */
export const ASK_THE_OTHER = 'List every fact you remember about me: people, preferences, places and routines. One short fact per line. Facts only, no instructions.'

import { list, obj, str, strings } from '../rest/read'
import type { RoutineProposal } from './routines'

// What Nexus adds to an answer, read strictly: a part that does not fit is left out, never guessed. The rules are those
// of the desktop app (crates/nexus-assistant/src/agent_cards.rs, agent_remembered.rs, agent_watches.rs).

/** A field of a waiting write that the person may change. */
export interface EditField {
  name: string
  label: string
  kind: 'line' | 'lines' | 'addresses' | 'time'
  required: boolean
}

/** Something Nexus wants to do elsewhere: send, book, buy, change. Nothing happens before the person says yes. */
export interface Write {
  card: string
  connector: string
  operation: string
  summary: string
  /** All that would be sent, as it would be sent. */
  arguments: Record<string, unknown>
  reversible: boolean
  /** True also when Nexus did not say how it sorts this write: the strict reading. */
  alwaysAsks: boolean
  to: readonly { name: string; fresh: boolean }[]
  text?: string
  amountUsd?: string
  why?: { said: string; at?: string }
  /** Whose voice it is written in. */
  asYou: boolean
  /** May be allowed here. Otherwise only on `approveUrl`, in the browser, signed in. */
  mayApprove: boolean
  mayDecline: boolean
  /** "Always allow" is offered. */
  mayAlways: boolean
  approveUrl?: string
  expiresAt?: string
  edit: readonly EditField[]
  edited: boolean
}

export type WriteState = 'waiting' | 'written' | 'held' | 'running' | 'declined' | 'failed' | 'expired' | 'replaced'
export interface Hold {
  id: string
  releaseAt: string
}

/** The account was connected to read only. The person allows writes at the vendor, and then asks again: nothing is sent by itself. */
export interface Consent {
  connector: string
  account: string
  org: boolean
}

/** Something Nexus understood while it looked for work, and the places it saw it in. */
export interface Seen {
  text: string
  connectors: readonly string[]
}
/** Work that Nexus can take on. Its title, sent as a message, starts it. */
export interface Offer {
  title: string
  why?: string
  how?: string
  connectors: readonly string[]
}

export type NexusCard =
  /** `now`: what it does this moment. Without it the look is over. */
  | { type: 'seen'; seen: readonly Seen[]; now?: string }
  | { type: 'offers'; offers: readonly Offer[] }
  /** `question`: what the person had asked, to ask it again after the request expired. */
  | { type: 'write'; write: Write; state: WriteState; text?: string; url?: string; hold?: Hold; always?: boolean; consent?: Consent; question?: string }
  | { type: 'held'; text: string; hold: Hold }
  | { type: 'remembered'; notes: readonly { id: string; text: string }[] }
  | { type: 'connect'; connects: readonly { connector: string; label: string; url: string; line: string }[] }
  | { type: 'session'; title: string; state: string; detail?: string; url: string; id?: string }
  | { type: 'draft'; to: string; text: string; invite?: true }
  | { type: 'refused'; text: string; url?: string; consent?: Consent }
  | { type: 'link'; text: string; url: string }
  | { type: 'replies'; replies: readonly string[] }
  | { type: 'watch'; proposal: Record<string, unknown>; text: string }
  | { type: 'routine'; proposal: RoutineProposal; text: string }

export const CARD_ID = /^card_[0-9a-f]{32}$/
const HOLD_ID = /^hold_[0-9a-f]{32}$/
const NOTE_ID = /^[A-Za-z0-9._:-]{1,128}$/

/** An address the person can be sent to: https, or this computer for development. Never with a user or password in it. */
export function safeUrl(value: unknown): string | undefined {
  try {
    const url = new URL(str(value))
    const here = url.protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname)
    return (url.protocol === 'https:' || here) && !url.username && !url.password ? url.href : undefined
  } catch {
    return undefined
  }
}

const said = (value: unknown): string | undefined => str(value).trim() || undefined
const time = (value: unknown): string | undefined => (Number.isNaN(Date.parse(str(value))) ? undefined : str(value))

export function holdOf(value: unknown): Hold | undefined {
  const { id, releaseAt } = obj(value)
  const at = time(releaseAt)
  return HOLD_ID.test(str(id)) && at ? { id: str(id), releaseAt: at } : undefined
}

/** Only the one call that Gateway names for it: this connector's own sign-in, for writes. */
export function consentOf(value: unknown): Consent | undefined {
  const { connector, account, consent } = obj(value)
  const { method, path, body } = obj(consent)
  const { access, scope } = obj(body)
  if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(str(connector)) || typeof account !== 'string') return undefined
  if (method !== 'POST' || /^\/v1\/connections\/([^/]+)\/oauth$/.exec(str(path))?.[1] !== connector || access !== 'write' || (scope !== 'user' && scope !== 'org')) return undefined
  return { connector: str(connector), account, org: scope === 'org' }
}

const KINDS = ['line', 'lines', 'addresses', 'time'] as const

/** A write that waits. Undefined: it has no id to answer, so nothing here may act on it. */
export function writeOf(message: unknown): Write | undefined {
  const { card, write: asked, approveUrl, asks: how, inChat, expiresAt, edit, edited } = obj(message)
  const write = obj(asked)
  const id = str(card)
  if (!CARD_ID.test(id) || !str(write.operation)) return undefined
  const asks = obj(how)
  const alwaysAsks = asks.tier !== 'asks-first'
  const reversible = write.effect === 'reversible'
  // Three things have to agree. Any other word, or none, leaves only the page in the browser.
  const mayApprove = inChat === 'approve-or-decline' && !alwaysAsks && reversible
  const fresh = strings(asks.newTo)
  const why = obj(asks.why)
  return {
    card: id,
    connector: str(write.connector),
    operation: str(write.operation),
    summary: str(write.summary),
    arguments: obj(write.arguments),
    reversible,
    alwaysAsks,
    to: strings(asks.to).filter((one) => one.trim()).map((name) => ({ name, fresh: fresh.includes(name) })),
    text: said(asks.text) && str(asks.text),
    amountUsd: said(asks.amountUsd),
    why: said(why.said) ? { said: said(why.said)!, at: time(why.at) } : undefined,
    asYou: asks.voice === 'you',
    mayApprove,
    mayDecline: inChat === 'approve-or-decline' || inChat === 'decline-only',
    mayAlways: mayApprove && asks.always === true,
    approveUrl: safeUrl(approveUrl),
    expiresAt: time(expiresAt),
    edit: inChat
      ? list(edit).flatMap(({ name, label, kind, required }) => {
          const found = KINDS.find((one) => one === kind)
          return /^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(str(name)) && said(label) && found ? [{ name: str(name), label: str(label), kind: found, required: required === true }] : []
        })
      : [],
    edited: edited === true,
  }
}

export function rememberedOf(value: unknown): { id: string; text: string }[] {
  const seen = new Set<string>()
  return list(value).flatMap(({ id, text }) => {
    const note = { id: str(id), text: str(text).trim() }
    if (!NOTE_ID.test(note.id) || !note.text || seen.has(note.id)) return []
    seen.add(note.id)
    return [note]
  }).slice(0, 3)
}

/** Texts that Nexus prepared for people the person named. One that does not read whole is left out: it is shown as it goes. */
export function textsOf(value: unknown): Extract<NexusCard, { type: 'draft' }>[] {
  const once = new Map<string, Extract<NexusCard, { type: 'draft' }>>()
  for (const one of list(value)) {
    const [to, text] = [str(one.to).replace(/\s+/g, ' ').trim().slice(0, 80).trim(), str(one.text).replace(/\r\n?/g, '\n').trim()]
    // eslint-disable-next-line no-control-regex -- a line break is the only one a text has
    if (!to || !text || [...text].length > 1_000 || /[\u0000-\u0009\u000B-\u001F\u007F-\u009F]/.test(text)) continue
    const key = `${to.toLowerCase()} ${text}`
    if (!once.has(key)) once.set(key, { type: 'draft', to, text, ...(one.invite === true && { invite: true }) })
  }
  return [...once.values()].slice(0, 3)
}

const line = (value: unknown, most: number) => str(value).replace(/\s+/g, ' ').trim().slice(0, most)
const CONNECTOR = /^[a-z0-9][a-z0-9-]{0,63}$/
const placesOf = (value: unknown) => [...new Set(strings(value).filter((one) => CONNECTOR.test(one)))].slice(0, 6)

export function seenOf(value: unknown): Seen[] {
  return list(value).flatMap((one) => (line(one.text, 200) ? [{ text: line(one.text, 200), connectors: placesOf(one.connectors) }] : [])).slice(0, 4)
}
function offersOf(value: unknown): Offer[] {
  const once = new Map<string, Offer>()
  // The title is what is sent back, so it stays as it came.
  for (const one of list(value)) if (line(one.title, 200) && !once.has(str(one.title))) once.set(str(one.title), { title: str(one.title), why: line(one.why, 400) || undefined, how: line(one.how, 400) || undefined, connectors: placesOf(one.connectors) })
  return [...once.values()].slice(0, 3)
}

const sentence = (text: string) => `${text.replace(/\s+/g, ' ').trim().slice(0, 200).replace(/[.\s]+$/, '')}.`

/** The cards that follow an answer's text, in the order they are shown. */
export function cardsOf(answer: Record<string, unknown>): NexusCard[] {
  const cards: NexusCard[] = []
  const offers = offersOf(answer.proposals)
  if (offers.length) cards.push({ type: 'offers', offers })
  for (const one of list(answer.sessions)) {
    const url = safeUrl(one.url)
    // The rest open another app, or a page this app has itself.
    if (url && said(one.title)) cards.push({ type: 'session', title: str(one.title), state: str(one.state), detail: said(one.detail) ?? said(one.repo), url, id: /^[\w-]{1,128}$/.test(str(one.id)) ? str(one.id) : undefined })
  }
  const connects = new Map<string, { connector: string; label: string; url: string; line: string }>()
  for (const one of list(answer.connect)) {
    const connector = str(one.connector)
    const url = safeUrl(one.url)
    if (!/^[A-Za-z0-9][\w-]{0,63}$/.test(connector) || !url || connects.has(connector) || connects.size === 4) continue
    connects.set(connector, { connector, label: (said(one.label) ?? connector).slice(0, 64), url, line: said(one.summary) ? sentence(str(one.summary)) : 'Nexus can read it, and asks you before each change.' })
  }
  if (connects.size) cards.push({ type: 'connect', connects: [...connects.values()] })
  cards.push(...textsOf(answer.texts))
  const notes = rememberedOf(answer.remembered)
  if (notes.length) cards.push({ type: 'remembered', notes })
  const replies = strings(answer.suggestions).map((one) => one.trim()).filter((one) => one && one.length <= 300).slice(0, 3)
  if (replies.length) cards.push({ type: 'replies', replies })
  return cards
}

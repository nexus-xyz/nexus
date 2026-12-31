import { webUrl } from '../security'

// The Browser's rules, without a browser (nexus-workbench/src/browser_routing).

/** What a person typed: an address, or words to search for. Null: something that the Browser does not open. */
export function addressOf(typed: string): string | null {
  const text = typed.trim()
  if (!text || text.length > 8_000) return null
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(text)) return webUrl(text)
  if (/^(javascript|data|file|blob|about|chrome|view-source|vbscript|app|nexus|mailto|tel):/i.test(text)) return null
  const local = /^(localhost|127(\.\d+){3}|0\.0\.0\.0|\[::1?\]|\d+(\.\d+){3}|[\w-]+\.(local|localhost|test))(:\d+)?([/?#]|$)/i.test(text)
  if (local) return webUrl(`http://${text}`)
  if (!/\s/.test(text) && /^[^/?#]+\.[a-z0-9-]{2,}(:\d+)?([/?#]|$)/i.test(text)) return webUrl(`https://${text}`)
  return `https://duckduckgo.com/?q=${encodeURIComponent(text)}`
}

/** `address` if it is a server on this computer, in a form that opens. */
export function loopback(address: unknown): URL | null {
  const href = webUrl(address)
  if (!href) return null
  const url = new URL(href)
  if (!['localhost', '127.0.0.1', '[::1]', '0.0.0.0', '[::]'].includes(url.hostname)) return null
  if (url.hostname === '0.0.0.0' || url.hostname === '[::]') url.hostname = 'localhost'
  return url
}

export const siteOf = (url: string) => (URL.canParse(url) ? new URL(url).host : '') || 'this site'

/** What a frame of a website may load. The rest would leave the web: files, apps, the app's own page. */
export const mayLoad = (url: string, main: boolean) => webUrl(url) !== null || /^https?:\/\//.test(url) || (main ? url === 'about:blank' : /^(about:(blank|srcdoc)|blob:|data:)/.test(url))

/** Electron and the app name themselves in it, and many sign-in pages refuse such a browser. */
export const plainAgent = (agent: string) => agent.replace(/\s(?!(?:Mozilla|AppleWebKit|Chrome|Safari|Gecko|Version)\/)[\w().-]+\/[\w.-]+/g, '')

// ---- Tabs nobody looks at --------------------------------------------------------------------------------------

/** After this long out of sight a page is put to sleep: it gives its memory back, and loads again when looked at. */
export const SLEEPS_AFTER = 30 * 60_000

/** A page that plays, that the person typed into, that the agent may use or that is still loading stays awake. */
export const maySleep = (tab: { url: string; shown: boolean; playing: boolean; loading: boolean; typed: boolean; agent: boolean; unseen: number }, after = SLEEPS_AFTER) =>
  !!tab.url && !tab.shown && !tab.playing && !tab.loading && !tab.typed && !tab.agent && tab.unseen >= after

// ---- Fields that no agent fills --------------------------------------------------------------------------------

export interface Field {
  type: string
  autocomplete: string
  name: string
  id: string
  label: string
  placeholder: string
}
export type Secret = 'a password' | 'a card number' | 'an ID number'

const AUTOFILL: Record<string, Secret> = { 'current-password': 'a password', 'new-password': 'a password', 'one-time-code': 'a password', 'cc-number': 'a card number', 'cc-csc': 'a card number', 'cc-exp': 'a card number', 'cc-exp-month': 'a card number', 'cc-exp-year': 'a card number' }
const runs = (text: string) => text.split(', ').map((run) => run.split(' '))
const WORDS: [Secret, string[][]][] = [
  ['a password', runs('password, passwd, passcode, passphrase')],
  ['a card number', runs('card number, cardnumber, cc number, cc num, ccnumber, credit card, debit card, cvc, cvv, cvc2, cvv2, csc, card verification, card security code')],
  ['an ID number', runs('ssn, social security, passport, national id, national identity, national insurance, identity card, identity number, id card, tax id, taxpayer id, driver license, drivers license, driver licence, drivers licence, driving licence, driving license')],
]
const has = (words: string[], run: string[]) => words.some((_, at) => run.every((word, i) => words[at + i] === word))
/** `cardNumber`, `card_number` and `Card number` give the same words. */
const fieldWords = (text: string) =>
  text
    .replace(/['’]/g, '')
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean)

/** What the field asks for, when only the person may fill it. A description that cannot be read counts as one. */
export function secretOf(field: unknown): Secret | null {
  if (typeof field !== 'object' || field === null) return 'a password'
  const text = (key: keyof Field) => String((field as Partial<Field>)[key] ?? '')
  if (text('type').toLowerCase() === 'password') return 'a password'
  for (const token of text('autocomplete').toLowerCase().split(/\s+/)) if (Object.hasOwn(AUTOFILL, token)) return AUTOFILL[token]!
  const words = (['name', 'id', 'label', 'placeholder'] as const).flatMap((key) => fieldWords(text(key)))
  return WORDS.find(([, all]) => all.some((run) => has(words, run)))?.[0] ?? null
}

// ---- Nexus's gate -------------------------------------------------------------------------------------------

/**
 * What Nexus's gate says with each call (nexus-workbench/src/browser_routing/gate.rs, `Word`): whether every site is
 * allowed, else the hosts that are, and what to do about a purchase. The engine decides each site and purchase, and asks
 * the person on any app. The Browser only keeps its word: no page on a host without a yes is read or driven.
 */
export interface Word {
  all: boolean
  hosts: string[]
  purchase: null | 'unsaid' | 'no' | 'check' | { confirmed: string }
}
export const GATE_FIELD = '_nexus'
export const REPLY_FIELD = 'nexusGate'
export const UNCHECKED = 'Nexus did not check this browser call. Update Nexus where this session runs.'
export const CHANGED = 'The page changed after the person said yes, so nothing was bought. Read it again.'
export const UNSAID = 'This looks like a purchase. If it is, call again with purchase: true. If it is not, call again with purchase: false.'

/** The gate's word in a call's arguments. Null: no gate checked the call. */
export function wordOf(args: unknown): Word | null {
  const word = (args as Record<string, unknown> | null)?.[GATE_FIELD] as Partial<Word> | undefined
  if (!word || typeof word !== 'object' || typeof word.all !== 'boolean' || !Array.isArray(word.hosts)) return null
  const { purchase = null } = word
  const known = purchase === null || purchase === 'unsaid' || purchase === 'no' || purchase === 'check' || (typeof purchase === 'object' && typeof purchase.confirmed === 'string')
  return known ? { all: word.all, hosts: word.hosts.filter((host): host is string => typeof host === 'string'), purchase } : null
}

/** The host of a web address, with a port that is not the default one, as the engine compares it. Null: no website. */
export const hostOf = (url: string) => (webUrl(url) ? new URL(url).host : null)

/** Whether the gate lets the agent read and drive the page at `url`. A page that is no website, as `about:blank`, needs no yes. */
export const allows = (word: Word, url: string) => {
  const host = hostOf(url)
  return host === null || word.all || word.hosts.includes(host)
}

/** What the Browser answers instead of acting on the page at `url`, whose host has no yes. `result`: the action ran, and moved the page there. */
export const needsSite = (url: string, result?: Record<string, unknown>) => (result ? { [REPLY_FIELD]: 'site', url, done: true, result } : { [REPLY_FIELD]: 'site', url, done: false })

/** What the Browser answers to have a purchase on the page at `url` confirmed: the control as the person says yes to it. */
export const needsPurchase = (url: string, control: string) => ({ [REPLY_FIELD]: 'purchase', url, control })

/** Words of a control that make a click look like a purchase (nexus-workbench/src/browser_routing/purchase.rs): whole words, in any case. */
const PURCHASE = runs('buy, pay, purchase, subscribe, place order, checkout, upgrade')

/** Whether a control's own words say an obvious purchase word. */
export const looksLikePurchase = (words: string) => {
  const all = words.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
  return PURCHASE.some((run) => has(all, run))
}

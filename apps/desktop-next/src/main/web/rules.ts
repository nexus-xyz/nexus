import { webUrl } from '../security'

// The Browser's rules, without a browser. Ports of crates/nexus-browser and nexus-workbench/src/browser_routing.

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

/**
 * What one yes for the agent covers: one site. A site is the host of the address, with its port. `www.` in front makes
 * no difference, and neither does http or https. Every other name is another site, also a subdomain: `mail.example.com`
 * is not `example.com`, and on hosts such as github.io each name belongs to someone else. What counts is where the page
 * is now, not how it came there. So after a redirect, a link or a step back to another site the agent asks again
 * before it sees or does anything, and so it does in a new tab. Empty: no site, and nothing covers that.
 */
export const yesSite = (url: string) => (webUrl(url) ? new URL(url).host.replace(/^www\.(?=[^.]+\.)/, '') : '')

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

// ---- Purchases -------------------------------------------------------------------------------------------------

/** What a click would press, as the page script describes it. */
export interface Control {
  text: string
  label: string
  title: string
  /** The words of the buttons and links it is inside of: they get the click too. */
  outer: string
  submits: boolean
  /** A field to fill or a box to tick, which a click only enters or ticks. */
  fills: boolean
  /** The text around it, where a total shows. */
  near: string
  totals: string
    /** `card`: a payment field, or the frame of a company that takes payments. `priced`: an amount of money, in any language. */
  page: { url: string; title: string; card: boolean; priced: boolean; fields: Field[] }
}
const PURCHASE = runs('buy, pay, purchase, subscribe, place order, place my order, place your order, submit order, submit payment, confirm order, confirm and pay, confirm purchase, confirm payment, complete order, complete purchase, complete payment, order now, start subscription')
/** It fills a cart or a list. */
const NOT_PURCHASE = ['cart', 'basket', 'bag', 'wishlist']
const CHECKOUT = ['checkout', 'payment', 'billing', 'pay']
const CURRENCY = '(?:US\\$|CA\\$|A\\$|C\\$|NZ\\$|HK\\$|S\\$|R\\$|\\$|€|£|¥|₹|₩|₽|₺|₪|₫|₱|(?:USD|EUR|GBP|JPY|CAD|AUD|CHF|CNY|INR|BRL|MXN|SEK|NOK|DKK|PLN|NZD|SGD|HKD|KRW)\\b)'
const NUMBER = '(?:\\d{1,3}(?:[,.\\u202F\\u00A0 ]\\d{3})+(?:[.,]\\d{1,2})?|\\d+(?:[.,]\\d{1,2})?)'
const PRICE = new RegExp(`${CURRENCY}[\\u00A0 ]?${NUMBER}|${NUMBER}[\\u00A0 ]?(?:€|£|kr|zł|(?:USD|EUR|GBP|CHF|SEK|NOK|DKK|PLN)\\b)`, 'g')
const TOTAL = /\b(?:grand total|order total|total|amount due|to pay|you pay)\b/gi
const plainWords = (text: string) => text.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
const prices = (text: string) => (text.match(PRICE) ?? []).map((price) => price.trim())

/** The price after the last "Total", else the last price. */
export function totalIn(text: string): string | null {
  for (const mark of [...text.matchAll(TOTAL)].reverse()) {
    const [price] = prices(text.slice(mark.index + mark[0].length, mark.index + mark[0].length + 80))
    if (price) return price
  }
  return prices(text).at(-1) ?? null
}

const isControl = (value: unknown): value is Control => {
  const v = value as Partial<Control> | null
  return !!v && [v.text, v.label, v.title, v.outer, v.near, v.totals, v.page?.url, v.page?.title].every((one) => typeof one === 'string') && [v.submits, v.fills, v.page?.card, v.page?.priced].every((one) => typeof one === 'boolean') && Array.isArray(v.page?.fields)
}
// Card and account fields in other languages, and by the look of their example. Only for the question: a word such as
// `carte` is also a map, so these do not keep the agent from typing.
const PAYMENT_WORDS = /kartennummer|kreditkarte|karten-?nr|tarjeta|carte (de )?(cr[ée]dit|bancaire|bleue)|num[ée]ro de (la )?carte|carta di credito|numero (della )?carta|cart[ãa]o|kaartnummer|kortnummer|numer karty|номер карты|卡号|卡號|カード番号|카드 ?번호|\biban\b|(\d[ \u00A0-]?){12,}|\bMM ?\/ ?(YY|JJ|AA|GG)/iu
const forPayment = (field: Field) => secretOf(field) === 'a card number' || PAYMENT_WORDS.test([field?.name, field?.id, field?.label, field?.placeholder].join(' '))

/**
 * Whether the click may buy something, and the price. `sure`: its words or its form say so. Otherwise the page has a
 * price or a payment field, and then each press of a button or link asks: a button says "Buy" in any language, or
 * only shows a picture. A description that cannot be read counts as a purchase.
 */
export function purchaseOf(control: unknown): { price: string | null; sure: boolean } | null {
  if (!isControl(control)) return { price: null, sure: true }
  const { page } = control
  // Each on its own too: a cart as the picture on "Buy now" does not make it a button that fills a cart.
  const said = [control.text, control.label, control.title, control.outer].map(plainWords)
  const says = [...said, said.flat()].some((words) => PURCHASE.some((run) => has(words, run)) && !words.some((word) => NOT_PURCHASE.includes(word)))
  const path = URL.canParse(page.url) ? new URL(page.url).pathname : ''
  const card = page.card || page.fields.some(forPayment)
  const checkout = card || [...plainWords(path), ...plainWords(page.title)].some((word) => CHECKOUT.includes(word))
  const sure = says || (control.submits && checkout)
  if (!sure && (control.fills || !(card || page.priced))) return null
  return { price: prices(control.text)[0] ?? prices(control.label)[0] ?? totalIn(control.totals) ?? totalIn(control.near), sure }
}
/** The page changed the button after the person said yes: the yes was for something else. */
export const sameControl = (a: unknown, b: unknown) => {
  const print = (one: unknown) => isControl(one) && JSON.stringify([one.text, one.label, one.title, one.outer, one.page.url, purchaseOf(one)?.price])
  return print(a) !== false && print(a) === print(b)
}

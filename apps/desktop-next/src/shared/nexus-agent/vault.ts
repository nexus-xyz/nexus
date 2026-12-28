import { showHidden } from '../links'
import { obj, type Obj } from '../rest/read'

// Passwords and payment methods, as the agent service tells of them (today's app: crates/nexus-assistant/src/
// agent_vault.rs). It sends names, sites, masked accounts and what is allowed, never a password or a card number. This
// is read whole or not at all, and an answer that holds something shaped like a secret is thrown away unseen: a fault in
// the service then shows nothing. Nothing in here may put a part of an answer in an error.

export const MANAGER = { '1password': '1Password', bitwarden: 'Bitwarden', nexus: 'Nexus vault' } as const
export type Manager = keyof typeof MANAGER

/** `each`: Nexus asks at each use. `null`: it may not use the login. */
export type Allowed = { kind: 'each' } | { kind: 'until'; until: string } | null
export interface Login {
  id: string
  name: string
  site: string
  allowed: Allowed
  lastUsed: string | null
  /** The password manager's own remark about the password. */
  flag?: 'weak' | 'reused'
  account?: string
  source?: Manager
}
export interface PayCard {
  last4: string
  frozen: boolean
  spent: string
  limit: string
}
export interface Merchant {
  id: string
  name: string
  amount: string | null
  per: 'order' | 'ride' | 'booking'
  approval: 'asks_first' | 'face_id' | 'off'
}
/** A login that Nexus wants to use, and waits for. */
export interface LoginAsk {
  id: string
  name: string
  account: string
  manager: Manager
  site: string
  task: string
  /** The longer choice that it offers. `null`: once only. */
  until: string | null
  expiresAt: string
}
export interface VaultView {
  manager: { kind: Manager; vault: string } | null
  logins: Login[]
  /** `null`: there is no card. */
  card: PayCard | null
  merchants: Merchant[]
  applePay: boolean
  asks: LoginAsk[]
}
/** `phone`: it waits for the person's yes on their phone. */
export type Decided = 'approved' | 'declined' | 'phone'
export interface VaultUse {
  at: string
  what: string
  with: string | null
  approved: string | null
  result: string
}

const SECRET_KEYS = new Set(['password', 'passwd', 'passcode', 'passphrase', 'secret', 'pin', 'otp', 'totp', 'cvc', 'cvv', 'pan', 'card_number', 'cardnumber', 'number'])
/** Twelve or more digits, with at most one space or dash between two: a card number. */
const LONG_NUMBER = /\d(?:[ -]?\d){11}/

/** Whether something in there has the shape of a password, a code or a card number. */
export function holdsSecret(value: unknown, depth = 0): boolean {
  if (depth > 8) return true
  if (typeof value === 'string') return LONG_NUMBER.test(value)
  if (typeof value === 'number') return LONG_NUMBER.test(String(value))
  if (Array.isArray(value)) return value.some((one) => holdsSecret(one, depth + 1))
  if (typeof value !== 'object' || value === null) return false
  return Object.entries(value).some(([key, one]) => SECRET_KEYS.has(key.toLowerCase()) || holdsSecret(one, depth + 1))
}

// Each reader throws for what it does not know, and `whole` turns that into nothing at all.
const NO = new Error('unread')
const no = (): never => {
  throw NO
}
const is = (value: unknown): value is Obj => typeof value === 'object' && value !== null && !Array.isArray(value)
const fields = (value: unknown): Obj => (is(value) ? value : no())
const text = (value: unknown, most: number): string => (typeof value === 'string' && value.trim() !== '' && value.length <= most ? value : no())
const id = (value: unknown): string => (typeof value === 'string' && /^[A-Za-z0-9_-]{1,64}$/.test(value) ? value : no())
const time = (value: unknown): string => (typeof value === 'string' && value.length <= 40 && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)$/.test(value) && !Number.isNaN(Date.parse(value)) ? value : no())
const money = (value: unknown): string => (typeof value === 'string' && /^\d{1,9}(\.\d{1,2})?$/.test(value) ? value : no())
const one = <T extends string>(value: unknown, of: readonly T[]): T => of.find((each) => each === value) ?? no()
const orNull = <T>(value: unknown, read: (value: unknown) => T): T | null => (value === null ? null : read(value))
const orNone = <T>(value: unknown, read: (value: unknown) => T): T | undefined => (value === undefined ? undefined : read(value))
const all = <T>(value: unknown, most: number, read: (value: unknown) => T): T[] => (Array.isArray(value) && value.length <= most ? value.map(read) : no())
const manager = (value: unknown): Manager => one(value, Object.keys(MANAGER) as Manager[])

const allowed = (value: unknown): Allowed => {
  const { kind, until } = fields(value)
  return kind === 'each_use' ? { kind: 'each' } : kind === 'until' ? { kind: 'until', until: time(until) } : no()
}
const login = (value: unknown): Login => {
  const from = fields(value)
  return {
    id: id(from.id), name: text(from.name, 120), site: text(from.site, 253), allowed: orNull(from.grant, allowed), lastUsed: orNull(from.lastUsed, time),
    flag: orNone(from.flag, (flag) => one(flag, ['weak', 'reused'])), account: orNone(from.account, (account) => text(account, 80)), source: orNone(from.source, manager),
  }
}
const card = (value: unknown): PayCard => {
  const { last4, state, spent, limit, period } = fields(value)
  if (typeof last4 !== 'string' || !/^\d{4}$/.test(last4) || period !== 'month') return no()
  return { last4, frozen: one(state, ['active', 'frozen']) === 'frozen', spent: money(spent), limit: money(limit) }
}
const merchant = (value: unknown): Merchant => {
  const from = fields(value)
  return { id: id(from.id), name: text(from.merchant, 120), amount: orNull(from.amount, money), per: one(from.per, ['order', 'ride', 'booking']), approval: one(from.approval, ['asks_first', 'face_id', 'off']) }
}
const only = (from: Obj, names: readonly string[]) => Object.keys(from).every((name) => names.includes(name)) || no()
/** What a person says yes to, so more strictly: with a field that this app does not know, it could not show it all. */
const ask = (value: unknown): LoginAsk => {
  const from = fields(value)
  const wants = fields(from.login)
  only(from, ['id', 'login', 'manager', 'site', 'task', 'until', 'expiresAt'])
  only(wants, ['id', 'name', 'account'])
  id(wants.id)
  const account = text(wants.account, 80)
  if (account.replace(/\D/g, '').length > 4) return no()
  return { id: id(from.id), name: showHidden(text(wants.name, 120)), account: showHidden(account), manager: manager(from.manager), site: showHidden(text(from.site, 253)), task: showHidden(text(from.task, 400)), until: orNull(from.until, time), expiresAt: time(from.expiresAt) }
}

function whole<T>(body: unknown, read: (from: Obj) => T): T | undefined {
  if (!is(body) || holdsSecret(body)) return undefined
  try {
    return read(body)
  } catch {
    return undefined
  }
}

export const vaultOf = (body: unknown): VaultView | undefined =>
  whole(body, (from) => ({
    manager: orNull(from.manager, (value) => ({ kind: manager(fields(value).kind), vault: text(fields(value).vault, 120) })),
    logins: all(from.logins, 500, login),
    card: orNull(from.card, card),
    merchants: all(from.merchants, 50, merchant),
    applePay: typeof from.applePay === 'boolean' ? from.applePay : no(),
    asks: all(from.asks, 20, ask),
  }))

/** What a change came to. Without the vault as it is now, nobody knows. */
export const changedOf = (body: unknown): { vault: VaultView; stopped: number; decided?: Decided } | undefined => {
  const vault = vaultOf(obj(body).vault)
  if (!vault) return undefined
  return whole(body, ({ stopped, decided }) => ({
    vault,
    stopped: orNone(stopped, (value) => (Number.isInteger(value) && (value as number) >= 0 ? (value as number) : no())) ?? 0,
    decided: orNone(decided, (value) => (value === 'confirm_on_device' ? 'phone' : one(value, ['approved', 'declined']))),
  }))
}

export const usesOf = (body: unknown): VaultUse[] | undefined =>
  whole(body, ({ entries }) =>
    all(entries, 1000, (value) => {
      const from = fields(value)
      one(from.outcome, ['done', 'approved', 'refused'])
      return { at: time(from.at), what: text(from.what, 200), with: orNull(from.with, (name) => text(name, 120)), approved: orNull(from.approved, (name) => text(name, 120)), result: text(from.result, 120) }
    }),
  )
